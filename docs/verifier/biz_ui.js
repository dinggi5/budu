// 비즈니스 데이터 보호 — 브라우저 로컬 복호화 · SHA-256 원문 대조 패널.
// 키와 원문은 DOM 안에만 머물고 네트워크 요청을 보내지 않는다(전부 textContent 만 사용).
import * as V from "./verify.js";

const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};

const COPY = (ko) =>
  ko
    ? {
        xTitle: "비즈니스 데이터 복호화",
        xHint: "감사 비밀키(budu-x25519-sec:…)를 넣으면 브라우저 안에서만 복호화합니다. 키는 외부로 전송되지 않습니다.",
        xPlaceholder: "budu-x25519-sec:…",
        xBtn: "복호화",
        xClear: "지우기",
        xBadKey: "감사 비밀키 형식이 올바르지 않습니다.",
        xUnsupported: "이 브라우저는 WebCrypto X25519 복호화를 지원하지 않습니다 — 최신 Chrome·Safari·Firefox 로 열어 주세요.",
        xFail: "이 키로 복호화할 수 없습니다 — 다른 키이거나 암호문이 맞지 않습니다.",
        xOk: "✓ 브라우저에서 복호화했습니다.",
        hTitle: "원문 SHA-256 대조",
        hHint: "결제 때 기록한 원문(PO 번호·부서 코드 등)을 붙여 넣으면 온체인 솔트 해시와 대조합니다.",
        hPlaceholder: "원문 문자열 또는 JSON",
        hBtn: "해시 대조",
        hMatch: "✓ 온체인 해시와 정확히 일치합니다.",
        hDiff: "✕ 온체인 해시와 다릅니다.",
      }
    : {
        xTitle: "Decrypt confidential metadata",
        xHint: "Paste your audit secret key (budu-x25519-sec:…) to decrypt locally in this browser. The key never leaves this page.",
        xPlaceholder: "budu-x25519-sec:…",
        xBtn: "Decrypt",
        xClear: "Clear",
        xBadKey: "Invalid audit secret key format.",
        xUnsupported: "This browser doesn't support native WebCrypto X25519 — open this page in a current Chrome, Safari, or Firefox.",
        xFail: "Could not decrypt with this key — wrong key or mismatched ciphertext.",
        xOk: "✓ Decrypted locally in your browser.",
        hTitle: "Verify plaintext SHA-256",
        hHint: "Paste the original metadata (PO number, cost center, etc.) to verify against the salted on-chain hash.",
        hPlaceholder: "Original string or JSON",
        hBtn: "Verify hash",
        hMatch: "✓ Matches the on-chain hash.",
        hDiff: "✕ Does not match the on-chain hash.",
      };

function renderPlaintext(plain) {
  try {
    const obj = JSON.parse(plain);
    if (obj && typeof obj === "object" && !Array.isArray(obj)) {
      const entries = Object.entries(obj);
      if (entries.length > 0) {
        const dl = el("dl", "biz-kv");
        for (const [k, v] of entries) {
          dl.append(el("dt", null, k));
          const text = typeof v === "string" ? v : JSON.stringify(v);
          dl.append(el("dd", "mono", text));
        }
        return dl;
      }
    }
  } catch {
    // JSON 이 아니면 평문으로 표시
  }
  return el("pre", "biz-plain mono", plain);
}

export function buildBizPanel(bizRow, ko) {
  if (!bizRow || (!bizRow.cipher && bizRow.mode !== "h")) return null;
  const c = COPY(ko);
  const box = el("section", "biz-box");

  if (bizRow.cipher) {
    box.append(el("p", "biz-title", c.xTitle));
    box.append(el("p", "biz-hint", c.xHint));
    const form = el("form", "biz-form");
    form.autocomplete = "off";
    const input = el("input", "mono");
    input.type = "password";
    input.spellcheck = false;
    input.placeholder = c.xPlaceholder;
    input.setAttribute("aria-label", c.xTitle);
    const btn = el("button", "biz-btn", c.xBtn);
    btn.type = "submit";
    const clearBtn = el("button", "biz-ghost", c.xClear);
    clearBtn.type = "button";
    clearBtn.hidden = true;
    form.append(input, btn, clearBtn);
    const result = el("div", "biz-result");
    box.append(form, result);

    clearBtn.addEventListener("click", () => {
      input.value = "";
      result.replaceChildren();
      clearBtn.hidden = true;
    });

    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      const sk = V.parseSecretKey(input.value);
      input.value = "";
      if (!sk) {
        result.replaceChildren(el("p", "biz-status fail", c.xBadKey));
        clearBtn.hidden = false;
        return;
      }
      btn.disabled = true;
      try {
        const plain = await V.openX25519(sk, bizRow.mandateTag, bizRow.nonce, bizRow.cipher);
        result.replaceChildren(el("p", "biz-status ok", c.xOk), renderPlaintext(plain));
      } catch (err) {
        const msg = err?.message === "unsupported-browser" ? c.xUnsupported : c.xFail;
        result.replaceChildren(el("p", "biz-status fail", msg));
      } finally {
        sk.fill(0);
        clearBtn.hidden = false;
        btn.disabled = false;
      }
    });
    return box;
  }

  // SHA-256 원문 대조 패널
  box.append(el("p", "biz-title", c.hTitle));
  box.append(el("p", "biz-hint", c.hHint));
  const form = el("form", "biz-form biz-form-col");
  form.autocomplete = "off";
  const area = el("textarea", "mono");
  area.rows = 2;
  area.spellcheck = false;
  area.placeholder = c.hPlaceholder;
  area.setAttribute("aria-label", c.hTitle);
  const btn = el("button", "biz-btn", c.hBtn);
  btn.type = "submit";
  form.append(area, btn);
  const result = el("div", "biz-result");
  box.append(form, result);

  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const got = await V.bizHash(bizRow.nonce, area.value);
    const ok = got === bizRow.hash;
    result.replaceChildren(el("p", `biz-status ${ok ? "ok" : "fail"}`, ok ? c.hMatch : c.hDiff));
  });
  return box;
}
