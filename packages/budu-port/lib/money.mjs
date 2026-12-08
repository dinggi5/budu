// USDC 정수 마이크로단위(6자리) 변환 · 도메인 검증(`/.well-known/budu.json`) · 잠금 · 원자적 JSON 저장 헬퍼.

import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { isValidSolanaAddress } from "./config.mjs";

export const USDC_DECIMALS = 6;
export const USDC_UNIT = 1_000_000n;

const MAX_BUDU_JSON_BYTES = 64 * 1024;
const MAX_SIGNER_FILE_BYTES = 16 * 1024;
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

/** `docs/verifier/verify.js` · `identity.rs` 와 동일한 도메인 정규화 규칙(IP·포트·쿼리·`..` 거부). */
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

/** 응답 본문을 스트림으로 읽으며 `maxBytes` 초과 즉시 취소한다(비스트림 대용량 버퍼링 거부). */
async function readBoundedResponseBuffer(res, maxBytes) {
  const cl = Number(res.headers?.get?.("content-length"));
  if (Number.isFinite(cl) && cl > maxBytes) return { ok: false, reason: "too_large" };

  if (res.body && typeof res.body.getReader === "function") {
    const reader = res.body.getReader();
    const chunks = [];
    let total = 0;
    try {
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        const chunk = Buffer.from(value.buffer, value.byteOffset, value.byteLength);
        total += chunk.byteLength;
        if (total > maxBytes) {
          try {
            await reader.cancel();
          } catch {
            /* ignore cancel error */
          }
          return { ok: false, reason: "too_large" };
        }
        chunks.push(chunk);
      }
      return { ok: true, buf: Buffer.concat(chunks, total) };
    } catch {
      return { ok: false, reason: "read_error" };
    }
  }
  if (res.body && typeof res.body[Symbol.asyncIterator] === "function") {
    const chunks = [];
    let total = 0;
    try {
      for await (const raw of res.body) {
        const chunk = Buffer.isBuffer(raw) ? raw : Buffer.from(raw);
        total += chunk.byteLength;
        if (total > maxBytes) return { ok: false, reason: "too_large" };
        chunks.push(chunk);
      }
      return { ok: true, buf: Buffer.concat(chunks, total) };
    } catch {
      return { ok: false, reason: "read_error" };
    }
  }
  return { ok: false, reason: "read_error" };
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

  const body = await readBoundedResponseBuffer(res, MAX_BUDU_JSON_BYTES);
  if (!body.ok) {
    return { ok: false, state: body.reason === "too_large" ? "format" : "unreachable", name: "" };
  }
  let parsed;
  try {
    parsed = JSON.parse(body.buf.toString("utf8"));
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

/** 게이트웨이 서명자 JSON 파일에서 32바이트 비밀키를 안전하게 읽는다(오류 메시지에 키 원문 미노출). */
export function parseSignerKeyBytes(filePath) {
  let rawText;
  try {
    const st = fs.lstatSync(filePath);
    if (!st.isFile()) throw new Error("not_file");
    if (st.size > MAX_SIGNER_FILE_BYTES) throw new Error("too_large");
    rawText = fs.readFileSync(filePath, "utf8");
  } catch {
    throw new Error("게이트웨이 서명자 파일을 열 수 없습니다(일반 파일·16 KiB 이하 필요).");
  }
  let parsed;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    throw new Error("게이트웨이 서명자 파일의 JSON 형식이 올바르지 않습니다.");
  }
  const arr = Array.isArray(parsed) ? parsed : Array.isArray(parsed?.secret) ? parsed.secret : null;
  if (!arr || (arr.length !== 32 && arr.length !== 64)) {
    throw new Error("게이트웨이 서명자 파일에 32바이트(또는 64바이트) 키 배열이 필요합니다.");
  }
  const secret = arr.slice(0, 32);
  for (let i = 0; i < secret.length; i += 1) {
    const b = secret[i];
    if (typeof b !== "number" || !Number.isInteger(b) || b < 0 || b > 255) {
      throw new Error("게이트웨이 서명자 키 배열에 0~255 범위 밖의 값이 있습니다.");
    }
  }
  return Uint8Array.from(secret);
}

function isPidAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return e?.code === "EPERM";
  }
}

const FSYNC_DIR_UNSUPPORTED = new Set(["EINVAL", "EROFS", "EBADF", "EPERM", "ENOSYS", "ENOTSUP", "EISDIR"]);

function fsyncParentDir(dir) {
  if (process.platform === "win32") return;
  let dfd = null;
  try {
    dfd = fs.openSync(dir, "r");
    fs.fsyncSync(dfd);
  } catch (err) {
    // 디렉터리 fsync 미지원 가상 파일시스템 오류만 예외 처리하고 EIO 등 실장애는 호출자에게 전파한다.
    if (!FSYNC_DIR_UNSUPPORTED.has(err?.code)) throw err;
  } finally {
    if (dfd !== null) {
      try {
        fs.closeSync(dfd);
      } catch {
        /* ignore */
      }
    }
  }
}

/** 원장 파일에 단일 프로세스 배타적 잠금(`.lock`)을 획득한다. 실행 중인 서버와 CLI 동시 덮어쓰기를 차단한다. */
export function acquireLedgerLock(filePath) {
  const lockPath = `${filePath}.lock`;
  fs.mkdirSync(path.dirname(lockPath), { recursive: true });
  const token = crypto.randomBytes(12).toString("hex");
  const host = os.hostname();
  const payload = `${JSON.stringify({ pid: process.pid, host, token, started_at: new Date().toISOString() })}\n`;

  for (let attempt = 0; attempt < 2; attempt += 1) {
    let fd = null;
    try {
      fd = fs.openSync(lockPath, "wx", 0o600);
      fs.writeFileSync(fd, payload, "utf8");
      fs.fsyncSync(fd);
      fs.closeSync(fd);
      fd = null;
      let released = false;
      return {
        lockPath,
        release() {
          if (released) return;
          released = true;
          try {
            const cur = JSON.parse(fs.readFileSync(lockPath, "utf8"));
            if (cur?.token === token) fs.unlinkSync(lockPath);
          } catch {
            /* already removed */
          }
        },
      };
    } catch (e) {
      if (fd !== null) {
        try {
          fs.closeSync(fd);
        } catch {
          /* ignore */
        }
      }
      if (e?.code !== "EEXIST") throw e;
      if (attempt === 0) {
        // 배타적 `.reap` 잠금 안에서 동일 호스트의 종료 확인 가능한 PID(>1) 잔여 잠금만 정리한다(컨테이너 PID 1 충돌 방지).
        const reapPath = `${lockPath}.reap`;
        let reapFd = null;
        let reaped = false;
        try {
          reapFd = fs.openSync(reapPath, "wx", 0o600);
          const existing = JSON.parse(fs.readFileSync(lockPath, "utf8"));
          const sameHost = typeof existing?.host === "string" && existing.host === host;
          const deadOtherPid =
            sameHost && Number.isInteger(existing?.pid) && existing.pid > 1 && existing.pid !== process.pid && !isPidAlive(existing.pid);
          if (deadOtherPid) {
            fs.unlinkSync(lockPath);
            reaped = true;
          }
        } catch {
          /* active lock or another starter is already reaping */
        } finally {
          if (reapFd !== null) {
            try {
              fs.closeSync(reapFd);
            } catch {
              /* ignore */
            }
            try {
              fs.unlinkSync(reapPath);
            } catch {
              /* ignore */
            }
          }
        }
        if (reaped) continue;
      }
      throw new Error(
        "LEDGER_FILE 이 이미 다른 프로세스(실행 중인 게이트웨이 서버 등)에서 사용 중입니다 — 실행 중인 서버에는 `--server <URL>` 와 `ADMIN_API_TOKEN` 으로 정산을 요청하세요.",
      );
    }
  }
  throw new Error("LEDGER_FILE 잠금을 획득하지 못했습니다.");
}

/** 임시 파일(0600)에 fsync 후 원자적 rename 으로 JSON 을 저장하고 바이트 길이를 반환한다. */
export function writeJsonAtomic(filePath, data, maxBytes = 0) {
  const buf = Buffer.from(`${JSON.stringify(data, null, 2)}\n`, "utf8");
  if (maxBytes > 0 && buf.byteLength > maxBytes) {
    throw new Error(`저장할 원장 크기(${buf.byteLength} B)가 상한(${maxBytes} B)을 초과했습니다.`);
  }
  const dir = path.dirname(filePath);
  fs.mkdirSync(dir, { recursive: true });
  const tmp = path.join(dir, `.budu-port.tmp.${process.pid}.${crypto.randomBytes(6).toString("hex")}`);
  let fd = null;
  try {
    fd = fs.openSync(tmp, "wx", 0o600);
    fs.writeFileSync(fd, buf);
    fs.fsyncSync(fd);
    fs.closeSync(fd);
    fd = null;
    fs.renameSync(tmp, filePath);
    fsyncParentDir(dir);
    return buf.byteLength;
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
