// 설정 «회사 신원» 묶음 — 도메인 증명 파일 만들기와 확인.

import { useEffect, useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronDown, Globe } from "lucide-react";
import { cn } from "@/lib/cn";
import { inputBase } from "@/components/ui";
import { HelpTip } from "@/components/HelpTip";
import { t } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";
import { Section } from "./Section";

// ── 회사 신원 — 도메인 증명 ─────────────────────────────────────────────────────────────────

export type IdentityView = {
  domain: string;
  name: string;
  biz_reg_no?: string;
  lei?: string;
  url: string;
  json: string;
  wallet: string;
  other: boolean;
};
type IdentityCheck = { state: string; name: string };

const secondaryPill =
  "h-8 px-3.5 rounded-full text-sm text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] hover:not-disabled:bg-[var(--color-ivory-200)] dark:hover:not-disabled:bg-[var(--color-night-700)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--color-ok)] transition-colors disabled:opacity-50";

/** 회사 도메인·이름을 적으면 그 도메인에 올릴 budu.json 을 만들고, 필요할 때 펼쳐 보거나 올렸는지 확인한다.
 *  검증 페이지는 결제한 지갑이 이 파일에 있을 때 «그 도메인이 확인한 지갑» 이라고 보인다. 저장은 이 묶음 안에서 따로 한다. */
export function IdentitySection({ group }: { group?: string }) {
  const [view, setView] = useState<IdentityView | null>(null);
  const [domain, setDomain] = useState("");
  const [name, setName] = useState("");
  const [bizRegNo, setBizRegNo] = useState("");
  const [lei, setLei] = useState("");
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [check, setCheck] = useState<IdentityCheck | null>(null);
  const [checkError, setCheckError] = useState("");
  const [showFile, setShowFile] = useState(false);
  const [copied, copy, copiedText] = useCopy();
  const filePanelId = useId();

  useEffect(() => {
    let alive = true;
    invoke<IdentityView>("get_identity")
      .then((v) => {
        if (!alive) return;
        setView(v);
        setDomain(v.domain);
        setName(v.name);
        setBizRegNo(v.biz_reg_no ?? "");
        setLei(v.lei ?? "");
        if (!v.json) setShowFile(false);
        setError("");
      })
      .catch((e) => {
        if (alive) setError(String(e));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, []);

  const dirty =
    !!view &&
    (domain.trim() !== view.domain ||
      name.trim() !== view.name ||
      bizRegNo.trim() !== (view.biz_reg_no ?? "") ||
      lei.trim().toUpperCase() !== (view.lei ?? ""));

  async function save() {
    setBusy(true);
    setError("");
    setCheck(null);
    setCheckError("");
    try {
      const v = await invoke<IdentityView>("set_identity", {
        domain,
        name,
        bizRegNo: bizRegNo.trim(),
        lei: lei.trim(),
      });
      setView(v);
      setDomain(v.domain);
      setName(v.name);
      setBizRegNo(v.biz_reg_no ?? "");
      setLei(v.lei ?? "");
      if (!v.json) setShowFile(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function verify() {
    setBusy(true);
    setError("");
    setCheck(null);
    setCheckError("");
    try {
      setCheck(await invoke<IdentityCheck>("check_identity"));
    } catch (e) {
      setCheckError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const checkText = (c: IdentityCheck): string =>
    ({
      ok: t(`확인됨 — 검증 페이지가 «${c.name}» 으로 보입니다.`, `Confirmed — the verifier will show «${c.name}».`),
      redirect: t(
        "그 주소가 다른 곳으로 넘깁니다 — 넘기지 말고 그 주소에서 바로 줘야 합니다.",
        "That address redirects — the file must be served there directly.",
      ),
      missing: t("아직 그 자리에 파일이 없습니다.", "There's no file there yet."),
      format: showFile
        ? t(
            "파일 형식이 다릅니다 — 아래 인증 파일 내용을 그대로 올려 주세요.",
            "The file's format is off — upload the verification file below as is.",
          )
        : t(
            "파일 형식이 다릅니다 — «인증 파일 보기»의 내용을 그대로 올려 주세요.",
            "The file's format is off — open «Show verification file» and upload its contents as is.",
          ),
      wallet: t("파일에 이 신원의 지갑 주소가 없습니다.", "The file doesn't list this identity's wallet address."),
      cors: t(
        "파일은 맞지만 브라우저가 읽을 수 없습니다 — 서버가 Access-Control-Allow-Origin 을 보내야 합니다.",
        "The file is right, but browsers can't read it — the server must send Access-Control-Allow-Origin.",
      ),
      unreachable: t("도메인에 닿지 못했습니다.", "Couldn't reach the domain."),
      none: t("도메인과 이름을 먼저 저장해 주세요.", "Save a domain and name first."),
    })[c.state] ?? c.state;

  return (
    <Section
      icon={<Globe size={13} className="text-[var(--color-ok)]" />}
      title={t("회사 신원", "Company identity")}
      group={group}
      help={
        <HelpTip label={t("회사 신원 (도메인 인증)", "Company identity")} topic="identity">
          <p>
            {t(
              "회사 도메인에 인증 파일(budu.json)을 올려 두어, 거래하는 지갑이 실제 그 회사 지갑임을 증명합니다.",
              "Host a verification file (budu.json) on your company domain to prove this wallet belongs to your company.",
            )}
          </p>
        </HelpTip>
      }
      delay={0.18}
    >
      <p className="text-sm leading-relaxed text-[var(--color-ink-500)]">
        {t(
          "회사 도메인에 인증 파일(budu.json)을 올려 두어, 거래하는 지갑이 실제 그 회사 지갑임을 증명합니다.",
          "Host a verification file (budu.json) on your company domain to prove this wallet belongs to your company.",
        )}
      </p>
      <div className="mt-4 flex flex-col gap-2">
        <input
          value={domain}
          onChange={(e) => setDomain(e.target.value)}
          disabled={loading || busy}
          placeholder="haeun.co.kr"
          aria-label={t("회사 도메인", "Company domain")}
          spellCheck={false}
          autoCapitalize="off"
          className={cn(inputBase, "h-9 text-sm disabled:opacity-50")}
        />
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          disabled={loading || busy}
          placeholder={t("회사 이름", "Company name")}
          aria-label={t("회사 이름", "Company name")}
          maxLength={64}
          className={cn(inputBase, "h-9 text-sm disabled:opacity-50")}
        />
        <div className="grid grid-cols-1 min-[480px]:grid-cols-2 gap-2">
          <input
            value={bizRegNo}
            onChange={(e) => setBizRegNo(e.target.value)}
            disabled={loading || busy}
            placeholder={t("사업자등록번호 (선택 · 정산서 표기)", "Biz Reg No (optional)")}
            aria-label={t("사업자등록번호", "Business registration number")}
            maxLength={32}
            className={cn(inputBase, "h-9 text-sm disabled:opacity-50")}
          />
          <input
            value={lei}
            onChange={(e) => setLei(e.target.value)}
            disabled={loading || busy}
            placeholder={t("LEI 20자리 (선택 · 글로벌 전표)", "LEI 20 chars (optional)")}
            aria-label={t("LEI 코드", "LEI code")}
            maxLength={20}
            spellCheck={false}
            autoCapitalize="characters"
            className={cn(inputBase, "h-9 text-sm font-mono disabled:opacity-50")}
          />
        </div>
      </div>
      {view?.other && (
        <p className="mt-2 text-sm text-[var(--color-ink-500)] break-all">
          {t(
            `다른 계정(${view.wallet.slice(0, 4)}…${view.wallet.slice(-4)})에 묶여 있습니다. 옮기려면 도메인·이름을 지워 저장한 뒤 이 계정에서 다시 저장하세요.`,
            `Tied to another account (${view.wallet.slice(0, 4)}…${view.wallet.slice(-4)}). To move it, clear both fields and save, then save again from this account.`,
          )}
        </p>
      )}
      {error && <p className="mt-2 text-sm text-[var(--color-danger)] break-all">{error}</p>}
      <div className="mt-3 flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={save}
          disabled={busy || !dirty}
          className="h-8 px-4 rounded-full text-sm font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--color-ok)] disabled:opacity-50"
        >
          {t("저장하기", "Save")}
        </button>
        {view?.json && (
          <>
            <button
              type="button"
              onClick={verify}
              disabled={busy || dirty}
              className={secondaryPill}
            >
              {t("올렸는지 확인", "Check")}
            </button>
            <button
              type="button"
              onClick={() => setShowFile((v) => !v)}
              aria-expanded={showFile}
              aria-controls={filePanelId}
              className={cn(
                secondaryPill,
                "inline-flex items-center gap-1.5",
                showFile &&
                  "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)] text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]",
              )}
            >
              <span>
                {showFile
                  ? t("인증 파일 숨기기", "Hide verification file")
                  : t("인증 파일 보기", "Show verification file")}
              </span>
              <ChevronDown
                size={13}
                aria-hidden
                className={cn(
                  "shrink-0 transition-transform duration-[var(--duration-fast)]",
                  showFile && "rotate-180",
                )}
              />
            </button>
          </>
        )}
      </div>

      <div role="status" aria-live="polite" aria-atomic="true">
        {!dirty && check && (
          <p
            className={cn(
              "mt-2 text-sm",
              check.state === "ok" ? "text-[var(--color-ok)]" : "text-[var(--color-danger)]",
            )}
          >
            {checkText(check)}
          </p>
        )}
        {!dirty && checkError && (
          <p className="mt-2 text-sm text-[var(--color-danger)] break-all">{checkError}</p>
        )}
      </div>

      {view?.json && (
        <div id={filePanelId} hidden={!showFile} className={showFile ? "mt-4" : undefined}>
          {showFile && (
            <>
              {dirty && (
                <p className="mb-2 text-sm text-[var(--color-ink-500)]">
                  {t(
                    "현재 저장된 기준의 인증 파일입니다. 수정한 내용을 반영하려면 먼저 저장해 주세요.",
                    "Showing the last saved verification file. Save your changes to update it.",
                  )}
                </p>
              )}
              <p className="text-sm text-[var(--color-ink-500)]">{t("올릴 자리", "Upload to")}</p>
              <p className="mt-1 font-mono text-sm text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] break-all select-text">
                {view.url}
              </p>
              <pre className="mt-3 rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-4 py-3 font-mono text-sm text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] whitespace-pre-wrap break-all select-text">
                {view.json}
              </pre>
              <div className="mt-3 flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => copy(view.json)}
                  className={secondaryPill}
                >
                  {copied && copiedText === view.json
                    ? t("복사됨", "Copied")
                    : t("내용 복사", "Copy contents")}
                </button>
              </div>
            </>
          )}
        </div>
      )}
    </Section>
  );
}
