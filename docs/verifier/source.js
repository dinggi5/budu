// 원천 API 감사 증빙(`source_evidence`) 검증 — Rust `packages/budu-shared/src/agent_shared/source.rs` 와 동일 규칙.

export const VERIFY_PAGE_PREFIX = "https://dinggi5.github.io/budu/#tx=";
const HEX64 = /^[0-9a-f]{64}$/;
const MAINNET_ID = 101;
const DEVNET_ID = 103;

const isNonEmptyStr = (v) => typeof v === "string" && v.trim().length > 0;
const isSafeTxToken = (tx) => typeof tx === "string" && tx.length > 0 && !/[\s&#?/%]/.test(tx);

/** 확인한 체인(`chainId`)과 정산 tx(`txid`)로 공식 Budu Verify URL 을 재구성한다. */
export function canonicalVerifyUrl(txid, chainId) {
  const tx = typeof txid === "string" ? txid.trim() : "";
  if (!isSafeTxToken(tx)) return "";
  if (chainId === MAINNET_ID) return `${VERIFY_PAGE_PREFIX}${tx}`;
  if (chainId === DEVNET_ID) return `${VERIFY_PAGE_PREFIX}${tx}&net=devnet`;
  return "";
}

/** 추후 zkTLS · 공공기관 전자서명 증빙 훅 항목 모양 검사. */
function attestationShaped(a) {
  if (!a || typeof a !== "object" || Array.isArray(a)) return false;
  if (!isNonEmptyStr(a.kind) || typeof a.proof_hash !== "string" || !HEX64.test(a.proof_hash)) return false;
  if (a.verifier !== undefined && typeof a.verifier !== "string") return false;
  if (a.verified_at !== undefined && typeof a.verified_at !== "string") return false;
  return true;
}

/** `ReceiptBody.source_evidence` 모양 검사 — 없으면 통과(구버전 영수증 호환), 있으면 엄격 대조. */
export function sourceEvidenceShaped(se) {
  if (se === undefined || se === null) return true;
  if (typeof se !== "object" || Array.isArray(se)) return false;
  if (typeof se.source_hash !== "string" || !HEX64.test(se.source_hash)) return false;
  if (!isNonEmptyStr(se.source) || !isNonEmptyStr(se.provider) || !isNonEmptyStr(se.collected_at)) return false;
  if (typeof se.verify_url !== "string" || !se.verify_url.startsWith(VERIFY_PAGE_PREFIX)) return false;
  if (se.has_sample !== undefined && typeof se.has_sample !== "boolean") return false;
  if (se.raw_captured !== undefined && typeof se.raw_captured !== "boolean") return false;
  if (se.attestations !== undefined) {
    if (!Array.isArray(se.attestations) || se.attestations.length > 8) return false;
    if (!se.attestations.every(attestationShaped)) return false;
  }
  return true;
}

/** `verify_url` 이 확인한 정산 tx · 네트워크와 추가 파라미터(`&p=` 등) 없이 정확히 일치하는지 확인. */
export function verifyUrlMatchesTx(url, txid, chainId) {
  const expected = canonicalVerifyUrl(txid, chainId);
  return Boolean(expected) && url === expected;
}

/**
 * `judge()` 의 8번째 줄(`source`: 원천 API 감사 증빙) 판정.
 * 에이전트가 게이트웨이 보고 원문 해시를 서명·보관했다는 사실과, 원천 기관의 암호학적 검증(zkTLS · 기관 서명)은
 * 명확히 구분한다 — 브라우저에서 원천 기관 증명을 직접 검증하지 않은 상태에서는 `ok` 대신 정직한 `warn` 으로 표시한다.
 */
export function judgeSourceRow({ receipt, receiptRowState, tx, chain }) {
  const se = receipt?.source_evidence;
  if (!se) return { key: "source", state: "skip" };
  if (receiptRowState === "fail") {
    return { key: "source", state: "fail", why: "receipt", se };
  }
  if (!sourceEvidenceShaped(se)) {
    return { key: "source", state: "fail", why: "format", se };
  }
  const chainId = chain?.id ?? receipt?.chain_id;
  const signedTx = typeof receipt?.settle_tx === "string" ? receipt.settle_tx.trim() : "";
  if (!signedTx || signedTx !== tx.txid || !verifyUrlMatchesTx(se.verify_url, tx.txid, chainId)) {
    return { key: "source", state: "fail", why: "tx-mismatch", se };
  }
  if (receiptRowState === "warn") {
    return { key: "source", state: "warn", why: "signer-unknown", se };
  }
  if (se.source === "sample") {
    return { key: "source", state: "warn", why: "sample", se };
  }
  if (se.has_sample === true) {
    return { key: "source", state: "warn", why: "partial-sample", se };
  }
  if (se.raw_captured === false) {
    return { key: "source", state: "warn", why: "not-raw", se };
  }
  return { key: "source", state: "warn", why: "gateway-claimed", se };
}
