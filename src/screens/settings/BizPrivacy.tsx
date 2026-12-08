// 비즈니스 데이터 암호화 첨부 설정 — SHA-256 해시 또는 X25519 공개키 암호화.
// 선박명·B/L·인보이스·API 파라미터 등 기밀 메타데이터가 온체인 평문 Memo 로 노출되는 문제를 방지한다.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Lock } from "lucide-react";
import { cn } from "@/lib/cn";
import { inputBase } from "@/components/ui";
import { t } from "@/lib/i18n";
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
    setBusy(true);
    setError("");
    setSaved(false);
    try {
      const pair = await invoke<GeneratedBizKeypair>("generate_biz_keypair");
      setMode("x25519");
      setPubkey(pair.pubkey);
      setFreshSecret(pair.seckey);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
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
      delay={0.2}
    >
      <p className="text-sm leading-relaxed text-[var(--color-ink-500)]">
        {t(
          "선박명·B/L·인보이스 같은 비즈니스 기밀이 온체인 평문 메모로 노출되지 않도록 SHA-256 해시 또는 X25519 공개키 암호화로 기록합니다.",
          "Protect vessel names, B/Ls, invoices, and API params from appearing in plaintext on-chain using salted SHA-256 hashing or X25519 encryption.",
        )}
      </p>

      <div className="mt-4 flex gap-2">
        {(
          [
            ["sha256", t("SHA-256 해시", "SHA-256 hash")],
            ["x25519", t("X25519 암호화", "X25519 encryption")],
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

      {mode === "x25519" && (
        <div className="mt-4 flex flex-col gap-2">
          <label className="text-sm text-[var(--color-ink-500)]">
            {t("감사·재무팀 X25519 공개키", "Audit / finance X25519 public key")}
          </label>
          <input
            value={pubkey}
            onChange={(e) => {
              setPubkey(e.target.value);
              setFreshSecret("");
              setSaved(false);
            }}
            placeholder="budu-x25519-pub:…"
            aria-label={t("감사 X25519 공개키", "Audit X25519 public key")}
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
              {t("감사 키 쌍 새로 만들기", "Generate audit keypair")}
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
                  "복호화 개인키(1회 표시 — 이 기기에 저장되지 않습니다)",
                  "Decryption secret key (shown once — not saved on this device)",
                )}
              </p>
              <p className="mt-1 text-sm leading-relaxed text-[var(--color-ink-500)]">
                {t(
                  "내부 재무팀·감사자에게 안전하게 전달해 보관하세요. Budu Verify 에서 이 키를 입력하면 암호화된 온체인 상세를 열람할 수 있습니다.",
                  "Share securely with your finance or audit team. Entering this key in Budu Verify decrypts attached on-chain metadata locally in the browser.",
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
                  {copiedSec ? t("복사됨", "Copied") : t("개인키 복사", "Copy secret key")}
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
