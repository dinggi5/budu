// USDC 정수 마이크로단위(6자리) 변환 · 도메인 검증(`/.well-known/budu.json`) · 원자적 JSON 저장 헬퍼.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { isValidSolanaAddress } from "./config.mjs";

export const USDC_DECIMALS = 6;
export const USDC_UNIT = 1_000_000n;

const MAX_BUDU_JSON_BYTES = 64 * 1024;
const DOMAIN_VERIFY_TIMEOUT_MS = 8000;

/** `"$0.06"` · `"0.06"` · `"0.06 USDC"` · `60000n` → 정수 USDC 마이크로단위(`BigInt`, 6자리). */
export function parseUsdcUnits(raw) {
  if (typeof raw === "bigint") {
    if (raw < 0n) throw new Error("USDC 단위는 음수일 수 없습니다.");
    return raw;
  }
  const s = String(raw ?? "")
    .trim()
    .replace(/^\$/, "")
    .replace(/\s*USDC$/i, "")
    .trim();
  if (!/^\d+(?:\.\d{1,6})?$/.test(s)) {
    throw new Error(`올바른 USDC 금액이 아닙니다: "${raw}"`);
  }
  const [whole, frac = ""] = s.split(".");
  return BigInt(whole) * USDC_UNIT + BigInt(frac.padEnd(USDC_DECIMALS, "0"));
}

/** 정수 USDC 마이크로단위 문자열(`"60000"`)을 검증된 `BigInt` 로 변환한다. */
export function parseMicroUnits(raw, fieldName = "units") {
  if (typeof raw === "bigint") {
    if (raw < 0n) throw new Error(`${fieldName} 는 음수일 수 없습니다.`);
    return raw;
  }
  const s = String(raw ?? "").trim();
  if (!/^\d+$/.test(s)) {
    throw new Error(`${fieldName} 는 0 이상의 정수 문자열이어야 합니다: "${raw}"`);
  }
  return BigInt(s);
}

/** 정수 USDC 마이크로단위(`BigInt`) → 정밀 십진 문자열(`60000n` → `"0.06"`, `0n` → `"0"`). */
export function formatUsdcUnits(units) {
  const n = typeof units === "bigint" ? units : parseMicroUnits(units);
  const whole = n / USDC_UNIT;
  const frac = n % USDC_UNIT;
  if (frac === 0n) return whole.toString();
  const fracStr = frac.toString().padStart(USDC_DECIMALS, "0").replace(/0+$/, "");
  return `${whole}.${fracStr}`;
}

/** `docs/verify.js` · `identity.rs` 와 동일한 도메인 정규화 규칙(IP·포트·쿼리·`..` 거부). */
export function normalizeDomain(raw) {
  const trimmed = String(raw ?? "").trim();
  if (!trimmed) return "";
  const body = (trimmed.startsWith("https://") ? trimmed.slice("https://".length) : trimmed).replace(/\/+$/, "");
  const parts = body.split("/");
  const host = (parts.shift() ?? "").toLowerCase();
  const labels = host.split(".");
  const labelOk = (l) => l.length > 0 && /^[a-z0-9-]+$/.test(l);
  const last = labels.at(-1) ?? "";
  const tldOk = (last.length >= 2 && /^[a-z]+$/.test(last)) || /^xn--[a-z0-9-]+$/.test(last);
  if (labels.length < 2 || !labels.every(labelOk) || !tldOk || host.length > 253) {
    return null;
  }
  const segs = [];
  for (const p of parts) {
    if (!p || p === "." || p === ".." || !/^[A-Za-z0-9._~-]+$/.test(p)) {
      return null;
    }
    segs.push(p);
  }
  return segs.length > 0 ? `${host}/${segs.join("/")}` : host;
}

/** 공급사 도메인의 `https://<domain>/.well-known/budu.json` 에 수취 지갑이 등재되어 있는지 검증한다(리다이렉트 금지). */
export async function verifySupplierDomain({ domain, payoutWallet, fetchImpl = globalThis.fetch }) {
  const norm = normalizeDomain(domain);
  if (!norm) return { ok: false, state: "invalid_domain", name: "" };
  if (!isValidSolanaAddress(payoutWallet)) return { ok: false, state: "invalid_wallet", name: "" };

  const url = `https://${norm}/.well-known/budu.json`;
  let res;
  try {
    res = await fetchImpl(url, {
      method: "GET",
      redirect: "manual",
      signal: AbortSignal.timeout(DOMAIN_VERIFY_TIMEOUT_MS),
      headers: { Accept: "application/json" },
    });
  } catch {
    return { ok: false, state: "unreachable", name: "" };
  }
  if (res.status >= 300 && res.status < 400) return { ok: false, state: "redirect", name: "" };
  if (res.status !== 200) return { ok: false, state: "missing", name: "" };

  const buf = Buffer.from(await res.arrayBuffer());
  if (buf.byteLength > MAX_BUDU_JSON_BYTES) return { ok: false, state: "format", name: "" };
  let parsed;
  try {
    parsed = JSON.parse(buf.toString("utf8"));
  } catch {
    return { ok: false, state: "format", name: "" };
  }
  if (!parsed || typeof parsed !== "object" || parsed.v !== 1) return { ok: false, state: "format", name: "" };
  const name = typeof parsed.name === "string" ? parsed.name.trim().slice(0, 64) : "";
  if (!name || !Array.isArray(parsed.wallets)) return { ok: false, state: "format", name: "" };
  const listed = parsed.wallets.some((w) => typeof w === "string" && w.trim() === payoutWallet.trim());
  if (!listed) return { ok: false, state: "wallet", name };
  return { ok: true, state: "ok", name, domain: norm };
}

/** 임시 파일(0600)에 fsync 후 원자적 rename 으로 JSON 을 저장한다. */
export function writeJsonAtomic(filePath, data) {
  const dir = path.dirname(filePath);
  fs.mkdirSync(dir, { recursive: true });
  const tmp = path.join(dir, `.budu-port.tmp.${process.pid}.${crypto.randomBytes(6).toString("hex")}`);
  let fd = null;
  try {
    fd = fs.openSync(tmp, "wx", 0o600);
    fs.writeFileSync(fd, `${JSON.stringify(data, null, 2)}\n`, "utf8");
    fs.fsyncSync(fd);
    fs.closeSync(fd);
    fd = null;
    fs.renameSync(tmp, filePath);
  } finally {
    if (fd !== null) {
      try {
        fs.closeSync(fd);
      } catch {
        /* ignore close error */
      }
    }
    try {
      if (fs.existsSync(tmp)) fs.unlinkSync(tmp);
    } catch {
      /* ignore cleanup error */
    }
  }
}

/** 관리자 Bearer 토큰을 상수 시간으로 대조한다(미설정 시 항상 false). */
export function verifyBearerToken(authHeader, expectedToken) {
  const expected = String(expectedToken ?? "").trim();
  if (!expected) return false;
  const raw = String(authHeader ?? "").trim();
  if (!raw.toLowerCase().startsWith("bearer ")) return false;
  const got = raw.slice(7).trim();
  if (!got) return false;
  const a = Buffer.from(got, "utf8");
  const b = Buffer.from(expected, "utf8");
  return a.length === b.length && crypto.timingSafeEqual(a, b);
}
