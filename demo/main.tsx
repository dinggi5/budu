import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { RotateCcw } from "lucide-react";
import App from "@/App";
import { t } from "@/lib/i18n";
import { listen } from "./bridge";
import { DEMO_PASSWORD, state, verifierUrl } from "./model";
import { announce, getNotice, requestPayment } from "./payments";
import "./style.css";

function reset() {
  for (const key of [
    "agents.lib",
    "ledger.lib",
    "sellers.lib",
    "homePanel",
    "journal",
    "tokensOpen",
    "vaultPanel",
    "vaultLog",
    "businessMode",
    "quickHelp",
    "hideZeroTokens",
    "lang",
  ]) {
    localStorage.removeItem("budu." + key);
  }
  sessionStorage.removeItem("budu.returnPage");
  sessionStorage.removeItem("budu.langReload");
  location.replace(location.pathname);
}

function Demo() {
  const [notice, setNotice] = useState(getNotice);
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    const off = listen("demo-notice", () => setNotice(getNotice()));
    const explorerOff = listen("demo-explorer", () =>
      announce(
        t(
          "모의 송금과 충전은 이 브라우저의 장부에 기록됩니다.",
          "Simulated transfers and top-ups are recorded in this browser.",
        ),
      ),
    );
    return () => {
      void Promise.all([off, explorerOff]).then((list) => list.forEach((unlisten) => unlisten()));
    };
  }, []);
  function copyPassword() {
    void navigator.clipboard?.writeText(DEMO_PASSWORD);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1400);
  }
  return (
    <>
      <header className="demo-bar">
        <div className="demo-heading">
          <strong>{t("부두 앱 체험", "Budu app demo")}</strong>
          <button type="button" className="demo-pw-badge" onClick={copyPassword} title={t("클릭해서 복사", "Click to copy")}>
            <span>{t("체험 비밀번호", "Demo password")}</span>
            <code>{DEMO_PASSWORD}</code>
            {copied && <em>{t("복사됨", "Copied")}</em>}
          </button>
        </div>
        <div className="demo-actions">
          <button className="demo-primary" disabled={!!state.pending} onClick={() => requestPayment(false)}>
            {t("AI 결제 요청 체험", "Try an AI payment")}
          </button>
          <button disabled={!!state.pending} onClick={() => requestPayment(true)}>
            {t("한도 초과 차단 체험", "Try exceeding the limit")}
          </button>
          <button className="demo-reset" onClick={reset}>
            <RotateCcw size={14} />
            {t("데모 초기화", "Reset demo")}
          </button>
        </div>
        <div role="status" className="demo-status">
          {notice.text}
          {notice.proof && (
            <a href={verifierUrl()} target="_blank" rel="noopener noreferrer">
              {t("검증기에서 devnet 실결제 예시 보기 ↗", "View a real devnet example ↗")}
            </a>
          )}
        </div>
      </header>
      <div className="demo-wallet">
        <App />
      </div>
    </>
  );
}
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Demo />
  </StrictMode>,
);
