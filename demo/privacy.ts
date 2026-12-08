import { amount, now, state, wallet } from "./model";

const X25519_PKCS8_HEAD = Uint8Array.from([
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x04, 0x22, 0x04, 0x20,
]);
const X25519_BASEPOINT = Uint8Array.from({ length: 32 }, (_, i) => (i === 0 ? 9 : 0));
const toB64Url = (b: Uint8Array) =>
  btoa(String.fromCharCode(...b)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");

const LOW_ORDER_X25519 = new Set([
  "0000000000000000000000000000000000000000000000000000000000000000",
  "0100000000000000000000000000000000000000000000000000000000000000",
  "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800",
  "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157",
  "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
]);

function isCanonicalFieldElem(b: Uint8Array): boolean {
  if ((b[31] & 0x80) !== 0) return false;
  if (b[31] < 0x7f) return true;
  for (let i = 1; i < 31; i++) if (b[i] !== 0xff) return true;
  return b[0] < 0xed;
}

function parseX25519Pub(raw: string): string | null {
  const t = raw.trim();
  if (!t || t.startsWith("budu-x25519-sec:")) return null;
  const body = t.startsWith("budu-x25519-pub:") ? t.slice("budu-x25519-pub:".length) : t;
  if (!/^[A-Za-z0-9_-]{43}$/.test(body)) return null;
  try {
    const bin = atob(body.replace(/-/g, "+").replace(/_/g, "/") + "=");
    const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
    if (bytes.length !== 32 || !isCanonicalFieldElem(bytes) || toB64Url(bytes) !== body) return null;
    const hex = Array.from(bytes, (x) => x.toString(16).padStart(2, "0")).join("");
    if (LOW_ORDER_X25519.has(hex)) return null;
    return `budu-x25519-pub:${body}`;
  } catch {
    return null;
  }
}

export function setDemoBizPrivacy(rawMode: string, rawPubkey: string) {
  const mode = rawMode.trim().toLowerCase();
  if (mode !== "sha256" && mode !== "x25519") {
    throw new Error("지원하지 않는 보호 방식입니다 (sha256 또는 x25519).");
  }
  const pkTrim = rawPubkey.trim();
  let pubkey = "";
  if (pkTrim) {
    const parsed = parseX25519Pub(pkTrim);
    if (!parsed) {
      throw new Error("올바른 X25519 공개키(budu-x25519-pub:…)가 아닙니다. 개인키가 아닌 공개키를 입력하십시오.");
    }
    pubkey = parsed;
  } else if (mode === "x25519") {
    throw new Error("X25519 암호화 모드에서는 감사 공개키(budu-x25519-pub:…)를 입력해야 합니다.");
  }
  state.bizPrivacy = { mode, pubkey };
  return state.bizPrivacy;
}

export async function generateDemoX25519(): Promise<{ pubkey: string; seckey: string }> {
  const sk = new Uint8Array(32);
  do {
    crypto.getRandomValues(sk);
  } while (sk.every((b) => b === 0));
  const pkcs8 = new Uint8Array(48);
  pkcs8.set(X25519_PKCS8_HEAD, 0);
  pkcs8.set(sk, 16);
  try {
    const skKey = await crypto.subtle.importKey("pkcs8", pkcs8, { name: "X25519" }, false, ["deriveBits"]);
    const baseKey = await crypto.subtle.importKey("raw", X25519_BASEPOINT, { name: "X25519" }, false, []);
    const pub = new Uint8Array(await crypto.subtle.deriveBits({ name: "X25519", public: baseKey }, skKey, 256));
    return { pubkey: `budu-x25519-pub:${toB64Url(pub)}`, seckey: `budu-x25519-sec:${toB64Url(sk)}` };
  } catch {
    throw new Error("이 브라우저는 X25519 키 생성을 지원하지 않습니다.");
  } finally {
    pkcs8.fill(0);
    sk.fill(0);
  }
}

const PAID_STATUSES = new Set(["sent", "signed", "settled", "unknown", "settle_failed"]);
const normResKey = (raw = "") => {
  try {
    const u = new URL(raw);
    return `${u.origin}${u.pathname.replace(/\/+$/, "") || "/"}`;
  } catch {
    return raw.split(/[?#]/)[0];
  }
};

export function hasRecentSame(
  req: { token: string; to: string; amount: string; resource?: string },
  forJob: boolean,
) {
  const want = amount(req.amount);
  const resKey = forJob ? normResKey(req.resource) : "";
  return wallet().history.some((r) => {
    if (!PAID_STATUSES.has(r.status) || now() - r.ts > 600) return false;
    if (forJob && r.status === "settled" && r.checked && r.delivered && !r.undelivered) return false;
    if (r.token !== req.token || r.to.trim() !== req.to.trim()) return false;
    if (forJob && normResKey(r.resource) !== resKey) return false;
    try {
      return amount(r.amount) === want;
    } catch {
      return true;
    }
  });
}
