// 비즈니스 데이터 암호화 첨부 설정 — SHA-256 해시 또는 X25519 공개키 암호화.
// 선박명·B/L·인보이스·API 파라미터 등 기밀 메타데이터가 온체인 평문 Memo 로 노출되는 문제를 방지한다.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Lock } from "lucide-react";
import { cn } from "@/lib/cn";
import { inputBase } from "@/components/ui";
import { HelpTip } from "@/components/HelpTip";
import { t } from "@/lib/i18n";
import { useClearOnHidden } from "@/lib/privacy";
import { useCopy } from "@/lib/useCopy";
import { Section } from "./Section";

type BizPrivacyView = { mode: string; pubkey: string };
type GeneratedBizKeypair = { pubkey: string; seckey: string };

/** 비즈니스 데이터 보호 설정 — SHA-256 해시 또는 X25519 감사 공개키를 설정한다.
 *  개인키(`budu-x25519-sec:…`)는 이 기기에 저장하지 않고 생성 시 한 번만 표시한다. */
export function BizPrivacySection({ group }: { group?: string }) {
  const [view, setView] = useState<BizPrivacyView | null>(null);
  const [mode, setMode] = useState<"sha256" | "x25519">("sha256");
  const [pubkey, setPubkey] = useState("");
  const [freshSecret, setFreshSecret] = useState("");
  const genSeq = useRef(0);
  const viewRef = useRef<BizPrivacyView | null>(null);
  const freshSecretRef = useRef("");
  viewRef.current = view;
  freshSecretRef.current = freshSecret;
  useClearOnHidden(() => {
    genSeq.current += 1;
    setBusy(false);
    if (freshSecretRef.current) {
      freshSecretRef.current = "";
      setFreshSecret("");
      if (viewRef.current) {
        setMode(viewRef.current.mode === "x25519" ? "x25519" : "sha256");
        setPubkey(viewRef.current.pubkey);
      }
    }
  });
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState("");
  const [copiedSec, copySec] = useCopy();
  const [copiedPub, copyPub] = useCopy();

  useEffect(() => {
    let alive = true;
    invoke<BizPrivacyView>("get_biz_privacy")
      .then((v) => {
        if (!alive) return;
        setView(v);
        setMode(v.mode === "x25519" ? "x25519" : "sha256");
        setPubkey(v.pubkey);
        setError("");
      })
      .catch((e) => {
        if (alive) setError(String(e));
      });
    return () => {
      alive = false;
    };
  }, []);

  const dirty = !!view && (mode !== view.mode || pubkey.trim() !== view.pubkey);

  async function generate() {
    const seq = ++genSeq.current;
    setBusy(true);
    setError("");
    setSaved(false);
    try {
      const pair = await invoke<GeneratedBizKeypair>("generate_biz_keypair");
      if (genSeq.current !== seq || document.hidden) return;
      setMode("x25519");
      setPubkey(pair.pubkey);
      setFreshSecret(pair.seckey);
    } catch (e) {
      if (genSeq.current === seq) setError(String(e));
    } finally {
      if (genSeq.current === seq) setBusy(false);
    }
  }

  async function save() {
    setBusy(true);
    setError("");
    setSaved(false);
    try {
      const v = await invoke<BizPrivacyView>("set_biz_privacy", { mode, pubkey });
      setView(v);
      setMode(v.mode === "x25519" ? "x25519" : "sha256");
      setPubkey(v.pubkey);
      setSaved(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Section
      icon={<Lock size={13} className="text-[var(--color-ok)]" />}
      title={t("비즈니스 데이터 보호", "Confidential metadata")}
      group={group}
      help={
        <HelpTip label={t("비즈니스 데이터 보호", "Confidential metadata")} topic="biz-privacy">
          <p>
            {t(
              "«비공개 확인값만 기록»은 업무 정보 원문 대신 확인값만 남겨, 나중에 원본 자료와 일치하는지만 대조할 때 씁니다.",
              "«Private checksum only» records a checksum instead of plain text so you can match it against your original records later.",
            )}
          </p>
          <p>
            {t(
              "유추하기 쉬운 정보까지 감추거나 재무·감사 담당자가 웹 검증 페이지에서 내용을 직접 풀어 봐야 한다면 «감사자 전용 암호화»를 고르세요.",
              "Choose «Auditor-only encryption» if outsiders could guess the details or when finance and auditors need to unlock them on the web verification page.",
            )}
          </p>
        </HelpTip>
      }
      delay={0.2}
    >
      <p className="text-sm leading-relaxed text-[var(--color-ink-500)]">
        {t(
          "선박명·항차·B/L·인보이스 같은 회사 내부 정보를 외부에 공개하지 않으면서도 거래 증빙으로 남깁니다.",
          "Keep vessel names, voyages, B/Ls, and invoices private while preserving verifiable payment records.",
        )}
      </p>

      <div className="mt-4 flex flex-wrap gap-2">
        {(
          [
            ["sha256", t("비공개 확인값만 기록 (기본)", "Private checksum only (default)")],
            ["x25519", t("감사자 전용 암호화", "Auditor-only encryption")],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            onClick={() => {
              setMode(id);
              setSaved(false);
              setError("");
              if (id !== "x25519") setFreshSecret("");
            }}
            className={cn(
              "h-8 px-3.5 rounded-full text-sm transition-colors",
              mode === id
                ? "bg-[var(--color-ok)] text-[var(--color-ok-fg)] font-semibold"
                : "text-[var(--color-ink-500)] shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]",
            )}
          >
            {label}
          </button>
        ))}
      </div>

      <p className="mt-2.5 text-sm leading-relaxed text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
        {mode === "sha256"
          ? t(
              "결제 금액·주소는 블록체인에 남지만 첨부한 업무 정보는 원문 대신 확인값만 기록되며, 내부 감사 때 원본 자료와 일치하는지만 확인합니다.",
              "Payment amounts and addresses remain on-chain, while attached trade details are stored as a checksum instead of plain text to match against original records during audits.",
            )
          : t(
              "아래에 암호화용 공개키를 등록해 두면, 대응하는 복호화 비밀키를 가진 재무·감사 담당자만 웹 검증 페이지 브라우저에서 바로 풀어 볼 수 있습니다.",
              "Save an encryption public key below; only finance or auditors holding the matching decryption secret key can unlock details in the web verification page.",
            )}
      </p>

      {mode === "x25519" && (
        <div className="mt-4 flex flex-col gap-2">
          <label className="text-sm text-[var(--color-ink-500)]">
            {t("암호화용 공개키 (감사·재무팀)", "Encryption public key (audit / finance)")}
          </label>
          <input
            value={pubkey}
            onChange={(e) => {
              setPubkey(e.target.value);
              setFreshSecret("");
              setSaved(false);
            }}
            placeholder="budu-x25519-pub:…"
            aria-label={t("암호화용 공개키", "Encryption public key")}
            spellCheck={false}
            autoCapitalize="off"
            className={cn(inputBase, "h-9 font-mono text-sm")}
          />
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => void generate()}
              disabled={busy}
              className="h-8 px-3.5 rounded-full text-sm shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] disabled:opacity-50"
            >
              {t("감사 열람 키 만들기", "Create auditor keypair")}
            </button>
            {pubkey.trim() && (
              <button
                type="button"
                onClick={() => copyPub(pubkey.trim())}
                className="h-8 px-3.5 rounded-full text-sm text-[var(--color-ink-500)] shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)]"
              >
                {copiedPub ? t("복사됨", "Copied") : t("공개키 복사", "Copy public key")}
              </button>
            )}
          </div>
          {freshSecret && (
            <div className="mt-2 rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-4 py-3">
              <p className="text-sm font-semibold text-[var(--color-danger)]">
                {t(
                  "복호화 비밀키 (1회 표시 · 이 기기에 저장되지 않습니다)",
                  "Decryption secret key (shown once · not saved on this device)",
                )}
              </p>
              <p className="mt-1 text-sm leading-relaxed text-[var(--color-ink-500)]">
                {t(
                  "내부 재무팀·감사자에게 안전하게 전달해 보관하세요. 웹 검증 페이지에 이 비밀키를 입력하면 암호화된 거래 상세를 브라우저에서 바로 열어 볼 수 있습니다.",
                  "Share securely with your finance or audit team. Entering this secret key on the web verification page unlocks attached transaction details right in the browser.",
                )}
              </p>
              <pre className="mt-2 font-mono text-sm break-all whitespace-pre-wrap select-text">
                {freshSecret}
              </pre>
              <div className="mt-2.5 flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => copySec(freshSecret)}
                  className="h-8 px-3.5 rounded-full text-sm font-medium bg-[var(--color-ok)] text-[var(--color-ok-fg)]"
                >
                  {copiedSec ? t("복사됨", "Copied") : t("비밀키 복사", "Copy secret key")}
                </button>
                <button
                  type="button"
                  onClick={() => setFreshSecret("")}
                  className="h-8 px-3 rounded-full text-sm text-[var(--color-ink-500)]"
                >
                  {t("숨기기", "Hide")}
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {error && <p className="mt-2 text-sm text-[var(--color-danger)] break-all">{error}</p>}
      <div className="mt-3 flex items-center gap-2">
        <button
          type="button"
          onClick={() => void save()}
          disabled={busy || !dirty}
          className="h-8 px-4 rounded-full text-sm font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)] disabled:opacity-50"
        >
          {t("저장하기", "Save")}
        </button>
        {saved && (
          <span className="text-sm text-[var(--color-ink-500)]">
            {t("저장되었습니다.", "Saved.")}
          </span>
        )}
      </div>
    </Section>
  );
}
