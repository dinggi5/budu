// x402 페이실리테이터 보안 래퍼 및 유료 경로 사전 가드 미들웨어.

import { canonicalPaidPath, isValidSolanaSignature, PAID_PATHS, safeErrorDetail } from "./config.mjs";
import { PAY_ON_SUCCESS_HEADER } from "./pay-on-success.mjs";
import { secondsUntilEndOfKstDay } from "./time.mjs";

/** 페이실리테이터 클라이언트를 감싸 정산 응답(네트워크·솔라나 서명)을 검증하고 오류 원문 노출을 막는다.
 *  `SettleError`(예: `settlement_pending`)와 `VerifyError` 는 SDK 재시도·프로토콜 처리가 유지되도록
 *  타입·사유·검증된 거래 서명은 보존하고 진단 문구만 정리한다. */
export function wrapFacilitatorClient(client, net, secrets = [], hooks = {}) {
  const safeReason = (raw, fallback) => {
    const s = String(raw ?? "").trim();
    return /^[a-z0-9_.:-]{1,64}$/i.test(s) ? s : fallback;
  };
  return {
    async getSupported() {
      try {
        return await client.getSupported();
      } catch (e) {
        console.error("facilitator supported error:", safeErrorDetail(e, secrets));
        throw new Error("페이실리테이터 지원 정보를 확인하지 못했습니다.");
      }
    },
    async verify(paymentPayload, paymentRequirements) {
      let res;
      try {
        res = await client.verify(paymentPayload, paymentRequirements);
      } catch (e) {
        console.error("facilitator verify error:", safeErrorDetail(e, secrets));
        if (e instanceof Error && e.name === "VerifyError") {
          const reason = safeReason(e.invalidReason, "invalid_payment");
          e.invalidReason = reason;
          e.invalidMessage = undefined;
          e.message = reason;
          throw e;
        }
        throw new Error("결제 검증 중 페이실리테이터 오류가 발생했습니다.");
      }
      if (res && !res.isValid) {
        return {
          isValid: false,
          invalidReason: safeReason(res.invalidReason, "invalid_payment"),
          ...(res.payer ? { payer: res.payer } : {}),
        };
      }
      return res;
    },
    async settle(paymentPayload, paymentRequirements) {
      hooks.onSettleStart?.();
      let res;
      try {
        res = await client.settle(paymentPayload, paymentRequirements);
      } catch (e) {
        console.error("facilitator settle error:", safeErrorDetail(e, secrets));
        if (e instanceof Error && e.name === "SettleError") {
          const reason = safeReason(e.errorReason, "settlement_failed");
          e.errorReason = reason;
          e.errorMessage = undefined;
          e.message = reason;
          e.network = net.id;
          e.transaction = isValidSolanaSignature(e.transaction) ? e.transaction.trim() : "";
          throw e;
        }
        throw new Error("결제 정산 중 페이실리테이터 오류가 발생했습니다.");
      } finally {
        hooks.onSettleEnd?.();
      }
      if (res?.success) {
        if (res.network !== net.id) {
          console.error("facilitator settle network mismatch:", { expected: net.id, got: res.network });
          return {
            success: false,
            errorReason: "settlement_network_mismatch",
            transaction: "",
            network: net.id,
          };
        }
        if (!isValidSolanaSignature(res.transaction)) {
          console.error("facilitator settle invalid signature");
          return {
            success: false,
            errorReason: "settlement_invalid_signature",
            transaction: "",
            network: net.id,
          };
        }
        return res;
      }
      // 실패 응답(HTTP 200 success:false)에서도 내부 진단 문구를 구매자에게 그대로 노출하지 않는다.
      return {
        success: false,
        errorReason: safeReason(res?.errorReason, "settlement_failed"),
        transaction: isValidSolanaSignature(res?.transaction) ? res.transaction.trim() : "",
        network: net.id,
        ...(res?.payer ? { payer: res.payer } : {}),
      };
    },
  };
}

/**
 * 결제 미들웨어 앞 가드:
 * 1) 종료 중이면 503으로 새 유료 요청 차단
 * 2) 유료 경로의 HEAD 는 본문 없이 과금되지 않게 405(Allow: GET) 반환
 * 3) 중복 슬래시·인코딩 슬래시 경로는 402 발급 전에 404로 차단
 * 4) 조건부 요청 헤더(If-None-Match / If-Modified-Since)를 제거해 304 빈 본문 정산 차단
 * 5) 요청별 AbortController·연결 종료 추적 + 통계·실패 응답 no-store 래핑
 */
export function createPaidGuardMiddleware({ reqStore, sold, isShuttingDown, onPaidStart, onPaidEnd }) {
  return (req, res, next) => {
    const rawPathname = String(req.originalUrl ?? req.path).split("?")[0];
    let decodedPathname = rawPathname;
    try {
      decodedPathname = decodeURIComponent(rawPathname);
    } catch {
      /* invalid percent-encoding */
    }
    const collapsedPath = decodedPathname.toLowerCase().replace(/\/+/g, "/").replace(/\/+$/, "");
    const isPaidCandidate = PAID_PATHS.includes(collapsedPath);

    if (isPaidCandidate && (/\/\//.test(rawPathname) || /%[0-9a-f]{2}/i.test(rawPathname))) {
      res.set("Cache-Control", "no-store");
      res.status(404).json({ error: "요청 경로 형식이 올바르지 않습니다." });
      return;
    }

    const paidPath = canonicalPaidPath(req.path, req.originalUrl);
    if (!paidPath) {
      next();
      return;
    }

    if (isShuttingDown()) {
      res.set("Cache-Control", "no-store");
      res.set("Connection", "close");
      res.status(503).json({ error: "서버가 종료 중입니다 — 결제는 정산되지 않습니다." });
      return;
    }

    if (req.method === "HEAD") {
      res.set("Allow", "GET");
      res.set("Cache-Control", "no-store");
      res.status(405).end();
      return;
    }

    if (req.method !== "GET") {
      res.set("Allow", "GET");
      res.set("Cache-Control", "no-store");
      res.status(405).json({ error: "GET 요청만 지원합니다." });
      return;
    }

    // `fresh` 가 `If-None-Match: *` 에 304 빈 본문을 내고 정산되는 것을 원천 차단.
    delete req.headers["if-none-match"];
    delete req.headers["if-modified-since"];

    const ac = new AbortController();
    const ctx = {
      res,
      paidPath,
      aborted: false,
      signal: ac.signal,
      relativeDateYmd: null,
      relativeMaxSecs: null,
    };
    onPaidStart();
    let released = false;
    const release = () => {
      if (released) return;
      released = true;
      onPaidEnd();
    };

    req.on("aborted", () => {
      ctx.aborted = true;
      ac.abort(new Error("client_aborted"));
    });
    res.on("close", () => {
      if (!res.writableEnded) {
        ctx.aborted = true;
        ac.abort(new Error("client_closed"));
      }
      release();
    });
    res.on("finish", () => {
      if (res.statusCode === 200 && res.writableFinished) sold[paidPath] += 1;
      release();
    });

    const writeHead = res.writeHead;
    res.writeHead = function (code, ...rest) {
      const status = typeof code === "number" ? code : res.statusCode;
      if (status !== 200) {
        res.setHeader("Cache-Control", "no-store");
        if (status >= 400 && status !== 402 && !res.getHeader(PAY_ON_SUCCESS_HEADER)) {
          res.setHeader(PAY_ON_SUCCESS_HEADER, "not-settled");
        }
      } else {
        if (res.getHeader("payment-response") || res.getHeader("x-payment-response")) {
          res.setHeader(PAY_ON_SUCCESS_HEADER, "settled");
        }
        if (ctx.relativeDateYmd && ctx.relativeMaxSecs != null) {
          // 정산이 KST 자정을 넘겨 끝난 경우 어제 날짜 자료가 캐시되지 않게 응답 직전에 TTL 을 다시 계산한다.
          const rem = Math.min(ctx.relativeMaxSecs, secondsUntilEndOfKstDay(ctx.relativeDateYmd));
          res.setHeader("Cache-Control", rem <= 0 ? "no-store" : `max-age=${rem}, private`);
        }
      }
      return writeHead.call(this, code, ...rest);
    };

    reqStore.run(ctx, next);
  };
}
