// 응답 메타 영수증(verify_url · source_hash) · 원천 API 감사 증빙 · 추후 증명(zkTLS · 전자서명) 확장 훅.

import crypto from "node:crypto";

export const META_RECEIPT_VERSION = 1;
export const VERIFY_PAGE_URL = "https://dinggi5.github.io/budu/";
export const SOURCE_HASH_HEADER = "X-Budu-Source-Hash";
export const VERIFY_URL_HEADER = "X-Budu-Verify-Url";
export const SUPPORTED_PROOF_HOOKS = Object.freeze(["zktls", "official-signature"]);

const SOURCE_AUDIT_SYM = Symbol.for("budu.sourceAudit");
const MAX_ATTESTATIONS = 8;
const ATTESTATION_TIMEOUT_MS = 1500;

/** UTF-8 문자열 또는 바이트 버퍼의 SHA-256 소문자 hex(64자). */
export function sha256Hex(raw) {
  const buf = Buffer.isBuffer(raw) ? raw : Buffer.from(String(raw ?? ""), "utf8");
  return crypto.createHash("sha256").update(buf).digest("hex");
}

/**
 * 하나 이상의 원천 API 응답 원문을 길이 접두 Canonical 포맷으로 묶어 단일 `source_hash` 를 산출한다.
 * 각 원천의 개별 SHA-256 · 바이트 수 · 수집 시각도 함께 보존해 회계·해사 감사 증빙으로 제공한다.
 */
export function buildSourceAudit({ source, provider, collectedAt, parts, rawCaptured = true, hasSample = undefined }) {
  const normalized = (parts ?? []).map((p, idx) => {
    const buf = Buffer.isBuffer(p.raw)
      ? p.raw
      : p.raw instanceof Uint8Array
        ? Buffer.from(p.raw.buffer, p.raw.byteOffset, p.raw.byteLength)
        : Buffer.from(String(p.raw ?? ""), "utf8");
    const partCaptured = p.rawCaptured !== undefined ? Boolean(p.rawCaptured) : Boolean(rawCaptured);
    return {
      id: String(p.id ?? `${source}:${idx}`),
      source: String(p.source ?? source),
      provider: String(p.provider ?? provider),
      sha256: sha256Hex(buf),
      bytes: buf.byteLength,
      collected_at: String(p.collectedAt ?? collectedAt),
      raw_captured: partCaptured,
      _buf: buf,
    };
  });

  let sourceHash;
  if (normalized.length === 1) {
    sourceHash = normalized[0].sha256;
  } else {
    const h = crypto.createHash("sha256");
    h.update("budu-source-bundle-v1\n", "utf8");
    for (const item of normalized) {
      h.update(`${item.id}\n${item.bytes}\n`, "utf8");
      h.update(item._buf);
      h.update("\n", "utf8");
    }
    sourceHash = h.digest("hex");
  }

  const allCaptured = normalized.length > 0 && Boolean(rawCaptured) && normalized.every((n) => n.raw_captured);
  const srcStr = String(source);
  const sampleFlag =
    hasSample !== undefined ? Boolean(hasSample) : srcStr === "sample" || normalized.some((n) => n.source === "sample");

  return {
    source: srcStr,
    provider: String(provider),
    collected_at: String(collectedAt),
    source_hash: sourceHash,
    raw_captured: allCaptured,
    has_sample: sampleFlag,
    sources: normalized.map(({ _buf, ...rest }) => rest),
  };
}

/** 응답 객체에 원천 API 감사 메타를 비열거(non-enumerable) 심볼로 부착한다(기존 JSON 구조·테스트 호환). */
export function attachSourceAudit(obj, audit) {
  if (obj && typeof obj === "object") {
    Object.defineProperty(obj, SOURCE_AUDIT_SYM, {
      value: audit,
      enumerable: false,
      configurable: true,
    });
  }
  return obj;
}

export function readSourceAudit(obj) {
  if (!obj || typeof obj !== "object") return null;
  return obj[SOURCE_AUDIT_SYM] ?? null;
}

/** 여러 하위 원천 감사 객체(예: 입항 브리핑의 파고·조석·혼잡)를 단일 복합 감사 객체로 합친다. */
export function combineSourceAudits({ source, provider, collectedAt, items }) {
  const valid = (items ?? []).filter(Boolean);
  const h = crypto.createHash("sha256");
  h.update("budu-source-composite-v1\n", "utf8");
  const sources = [];
  for (const item of valid) {
    h.update(`${item.source}\n${item.source_hash}\n`, "utf8");
    if (Array.isArray(item.sources) && item.sources.length > 0) {
      sources.push(...item.sources);
    } else {
      sources.push({
        id: item.source,
        source: item.source,
        provider: item.provider,
        sha256: item.source_hash,
        bytes: 0,
        collected_at: item.collected_at,
        raw_captured: item.raw_captured !== false,
      });
    }
  }
  const rawCaptured = valid.length > 0 && valid.every((it) => it.raw_captured !== false);
  const hasSample = valid.some((it) => it.source === "sample" || it.has_sample === true);
  return {
    source: String(source),
    provider: String(provider),
    collected_at: String(collectedAt),
    source_hash: h.digest("hex"),
    raw_captured: rawCaptured,
    has_sample: hasSample,
    sources,
  };
}

/** 1클릭 Budu Verify 검증 링크(`https://dinggi5.github.io/budu/#tx=<sig>`). */
export function buildVerifyUrl(settleTx, netKey = "mainnet") {
  const sig = String(settleTx ?? "").trim();
  if (!sig) return "";
  const suffix = netKey === "devnet" ? "&net=devnet" : "";
  return `${VERIFY_PAGE_URL}#tx=${encodeURIComponent(sig)}${suffix}`;
}

/**
 * 추후 zkTLS · 공공기관 전자서명 검증 훅 실행기.
 * 각 훅은 `{ kind, attest(ctx) => Promise<{ verifier, proof_hash, proof?, verified_at? } | null> }` 인터페이스를 구현한다.
 * 남은 요청 마감 시간(`deadlineMs`)과 취소 신호(`signal`)를 모든 훅이 병렬로 공유하며, 훅 실패는 격리한다.
 */
export async function runAttestationHooks(hooks, ctx, { signal = null, deadlineMs = ATTESTATION_TIMEOUT_MS } = {}) {
  if (!Array.isArray(hooks) || hooks.length === 0) return [];
  if (signal?.aborted) return [];
  const capMs = Math.max(0, Math.min(ATTESTATION_TIMEOUT_MS, Number.isFinite(deadlineMs) ? deadlineMs : ATTESTATION_TIMEOUT_MS));
  if (capMs <= 0) return [];

  const settled = await Promise.all(
    hooks.slice(0, MAX_ATTESTATIONS).map(async (hook) => {
      if (!hook || typeof hook.attest !== "function" || typeof hook.kind !== "string" || !hook.kind.trim()) {
        return null;
      }
      const ac = new AbortController();
      const onParentAbort = () => ac.abort(signal.reason ?? new Error("attestation_aborted"));
      if (signal) {
        if (signal.aborted) return null;
        signal.addEventListener("abort", onParentAbort, { once: true });
      }
      let timer = null;
      const timeoutPromise = new Promise((resolve) => {
        timer = setTimeout(() => {
          ac.abort(new Error("attestation_timeout"));
          resolve(null);
        }, capMs);
      });
      try {
        const out = await Promise.race([
          Promise.resolve().then(() => hook.attest({ ...ctx, signal: ac.signal })),
          timeoutPromise,
        ]);
        if (ac.signal.aborted || !out || typeof out !== "object") return null;
        const proofHash =
          typeof out.proof_hash === "string" && /^[0-9a-f]{64}$/.test(out.proof_hash)
            ? out.proof_hash
            : out.proof != null
              ? sha256Hex(typeof out.proof === "string" ? out.proof : JSON.stringify(out.proof))
              : "";
        if (!proofHash) return null;
        return {
          kind: hook.kind.trim().slice(0, 48),
          version: Number.isInteger(out.version) ? out.version : 1,
          verifier: String(out.verifier ?? "").trim().slice(0, 120),
          proof_hash: proofHash,
          verified_at: String(out.verified_at ?? new Date().toISOString()).slice(0, 64),
        };
      } catch {
        /* 증명 훅 오류가 본 응답을 깨뜨리지 않도록 격리 */
        return null;
      } finally {
        if (timer !== null) clearTimeout(timer);
        signal?.removeEventListener("abort", onParentAbort);
      }
    }),
  );
  return settled.filter(Boolean);
}

/** 정산 완료된 200 응답에 부착되는 표준 `meta_receipt` 객체 조립. */
export function buildMetaReceipt({ settleTx, net, sourceAudit, attestations = [] }) {
  return {
    v: META_RECEIPT_VERSION,
    verify_url: buildVerifyUrl(settleTx, net?.key ?? "mainnet"),
    settlement_tx: String(settleTx ?? ""),
    network: String(net?.id ?? ""),
    source_hash: sourceAudit.source_hash,
    source: sourceAudit.source,
    provider: sourceAudit.provider,
    collected_at: sourceAudit.collected_at,
    raw_captured: sourceAudit.raw_captured !== false,
    has_sample: Boolean(sourceAudit.has_sample || sourceAudit.source === "sample"),
    sources: sourceAudit.sources,
    attestations,
    proof_hooks: {
      version: 1,
      supported: [...SUPPORTED_PROOF_HOOKS],
    },
  };
}

/** 정산 직후 직렬화된 200 JSON 본문에 `meta_receipt` 필드를 주입한다. */
export function injectMetaReceiptIntoJson(rawBuf, metaReceipt) {
  try {
    const parsed = JSON.parse(rawBuf.toString("utf8"));
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      return { ok: false, buffer: rawBuf };
    }
    const merged = { ...parsed, meta_receipt: metaReceipt };
    return { ok: true, buffer: Buffer.from(JSON.stringify(merged), "utf8") };
  } catch {
    return { ok: false, buffer: rawBuf };
  }
}
