// 공공 업스트림 응답 인메모리 TTL 캐시 및 동시 요청 병합(singleflight).
// 무료 경로(/wave·/tide·/congestion)의 반복·동시 호출이 유료 브리핑(/busan-arrival-brief)의
// 기상청·공공데이터포털 일일 할당량을 소진하지 않도록 보호한다.

import { ROUTE_DEADLINE_MS } from "./config.mjs";

const UPSTREAM_EXPIRES_AT = Symbol.for("budu.upstreamExpiresAt");

export function attachUpstreamExpiresAt(obj, expiresAtMs) {
  if (!obj || typeof obj !== "object" || !Number.isFinite(expiresAtMs)) return obj;
  Object.defineProperty(obj, UPSTREAM_EXPIRES_AT, {
    value: expiresAtMs,
    enumerable: false,
    configurable: true,
    writable: true,
  });
  return obj;
}

export function readUpstreamExpiresAt(obj) {
  if (!obj || typeof obj !== "object") return null;
  const v = obj[UPSTREAM_EXPIRES_AT];
  return typeof v === "number" && Number.isFinite(v) ? v : null;
}

function makeAbortError(reason) {
  if (reason instanceof Error) return reason;
  const err = new Error(reason ? String(reason) : "The operation was aborted");
  err.name = "AbortError";
  return err;
}

function raceWithSignal(promise, signal) {
  if (!signal) return promise;
  if (signal.aborted) return Promise.reject(makeAbortError(signal.reason));
  return new Promise((resolve, reject) => {
    const onAbort = () => reject(makeAbortError(signal.reason));
    signal.addEventListener("abort", onAbort, { once: true });
    promise.then(
      (val) => {
        signal.removeEventListener("abort", onAbort);
        resolve(val);
      },
      (err) => {
        signal.removeEventListener("abort", onAbort);
        reject(err);
      },
    );
  });
}

/** TTL 캐시 + 동시 요청 병합(singleflight) + 동시 업스트림 수 상한을 제공한다. */
export function createUpstreamCache({
  maxEntries = 32,
  maxConcurrent = 4,
  fetchTimeoutMs = ROUTE_DEADLINE_MS,
  nowFn = () => Date.now(),
} = {}) {
  const entries = new Map();
  const inFlight = new Map();
  let activeFetches = 0;
  const waitQueue = [];

  const acquireSlot = (signal) => {
    if (signal?.aborted) return Promise.reject(makeAbortError(signal.reason));
    if (activeFetches < maxConcurrent) {
      activeFetches += 1;
      return Promise.resolve();
    }
    return new Promise((resolve, reject) => {
      const waiter = {
        resolve: () => {
          signal?.removeEventListener("abort", onAbort);
          activeFetches += 1;
          resolve();
        },
      };
      const onAbort = () => {
        const idx = waitQueue.indexOf(waiter);
        if (idx >= 0) waitQueue.splice(idx, 1);
        reject(makeAbortError(signal.reason));
      };
      signal?.addEventListener("abort", onAbort, { once: true });
      waitQueue.push(waiter);
    });
  };

  const releaseSlot = () => {
    activeFetches = Math.max(0, activeFetches - 1);
    const next = waitQueue.shift();
    if (next) next.resolve();
  };

  const setCached = (key, value, ttlSecs, validate) => {
    if (ttlSecs <= 0 || !value || typeof value !== "object") return;
    if (value.source === "sample") return;
    if (typeof validate === "function" && !validate(value)) return;
    if (entries.has(key)) entries.delete(key);
    while (entries.size >= maxEntries) {
      const oldest = entries.keys().next().value;
      if (oldest === undefined) break;
      entries.delete(oldest);
    }
    const expiresAt = nowFn() + ttlSecs * 1000;
    attachUpstreamExpiresAt(value, expiresAt);
    entries.set(key, { value, expiresAt });
  };

  async function getOrFetch(key, ttlSecs, fetcher, callerSignal = null, { validate = null } = {}) {
    if (callerSignal?.aborted) throw makeAbortError(callerSignal.reason);
    const hit = entries.get(key);
    if (hit) {
      if (hit.expiresAt > nowFn()) return hit.value;
      entries.delete(key);
    }

    let flight = inFlight.get(key);
    if (flight && flight.ac.signal.aborted) {
      // 이전 호출자 전원 취소로 이미 중단된 정리 중 요청에는 합류하지 않고 새 조회를 시작한다.
      flight = null;
    }
    if (!flight) {
      const sharedAc = new AbortController();
      const timeoutId = setTimeout(() => {
        const err = new Error(`업스트림 응답이 제한 시간(${fetchTimeoutMs}ms)을 초과했습니다.`);
        err.name = "TimeoutError";
        sharedAc.abort(err);
      }, fetchTimeoutMs);
      timeoutId.unref?.();

      const newFlight = {
        waiters: 0,
        settled: false,
        ac: sharedAc,
        promise: null,
      };
      newFlight.promise = (async () => {
        let acquired = false;
        try {
          await acquireSlot(sharedAc.signal);
          acquired = true;
          const val = await fetcher(sharedAc.signal);
          if (!sharedAc.signal.aborted) {
            setCached(key, val, ttlSecs, validate);
          }
          return val;
        } finally {
          newFlight.settled = true;
          clearTimeout(timeoutId);
          if (acquired) releaseSlot();
          if (inFlight.get(key) === newFlight) inFlight.delete(key);
        }
      })();
      // 공유 프라미스의 unhandled rejection 방지(대기 중인 각 호출자가 별도로 catch 한다).
      newFlight.promise.catch(() => {});
      inFlight.set(key, newFlight);
      flight = newFlight;
    }

    flight.waiters += 1;
    let released = false;
    const detachWaiter = () => {
      if (released) return;
      released = true;
      flight.waiters = Math.max(0, flight.waiters - 1);
      if (!flight.settled && flight.waiters === 0 && !flight.ac.signal.aborted) {
        flight.ac.abort(makeAbortError("all_callers_aborted"));
        if (inFlight.get(key) === flight) inFlight.delete(key);
      }
    };
    const onCallerAbort = () => detachWaiter();
    callerSignal?.addEventListener("abort", onCallerAbort, { once: true });
    try {
      return await raceWithSignal(flight.promise, callerSignal);
    } finally {
      callerSignal?.removeEventListener("abort", onCallerAbort);
      detachWaiter();
    }
  }

  return {
    getOrFetch,
    clear: () => entries.clear(),
    size: () => entries.size,
  };
}
