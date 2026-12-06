// 설정 보호의 두 창 — 평소엔 아무것도 안 보인다.
//   SealAlert    앱 밖에서 설정이 느슨해졌을 때(큰 창만). [되돌리기] / [바뀐 값 사용](비밀번호).
//                보호 기록이 지워졌으면 되돌릴 값이 없다 — 알리고 지금 값을 보여 준 뒤 [닫기] 하나. 닫으면 지금 값을 새 기준으로
//                서명한다(잠겨 있으면 비밀번호 창부터 — `seal_adopt` + `withUnlock`).
//   UnlockPrompt 잠긴 채 보호 대상 설정을 바꾸려 할 때 — 비밀번호로 세션을 풀고 그 일을 다시 한다(`lib/sealUnlock`).

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import { Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { notifySync } from "@/lib/sync";
import { isWindow } from "@/lib/win";
import { setUnlockAsker, withUnlock } from "@/lib/sealUnlock";
import { modalCard, modalOverlay, primaryBtn, secondaryBtn, PwInput, FieldHint } from "@/components/ui";

type SealItem = { label: string; before: string; after: string };
export type SealCheck = { state: "ok" | "changed" | "missing"; items: SealItem[]; digest?: string };

function Overlay({ children, label }: { children: React.ReactNode; label: string }) {
  return (
    <motion.div className={modalOverlay} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.18 }}>
      <motion.div
        role="alertdialog"
        aria-modal="true"
        aria-label={label}
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0, y: 6 }}
        transition={{ duration: 0.2, ease: [0.4, 0, 0.2, 1] }}
        className={cn(modalCard, "px-6 py-6")}
      >
        {children}
      </motion.div>
    </motion.div>
  );
}

export function SealAlert() {
  const [check, setCheck] = useState<SealCheck | null>(null);
  const [asking, setAsking] = useState(false);
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  const load = useCallback(() => {
    invoke<SealCheck>("seal_check")
      .then((c) => setCheck(c.state === "ok" ? null : c))
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!isWindow) return;
    load();
    const un = listen("seal-changed", load);
    window.addEventListener("focus", load);
    return () => {
      void un.then((f) => f());
      window.removeEventListener("focus", load);
    };
  }, [load]);

  if (!isWindow) return null;

  async function run(cmd: string, args?: Record<string, unknown>) {
    return act(() => invoke(cmd, args));
  }

  async function act(fn: () => Promise<unknown>) {
    setBusy(true);
    setErr(null);
    try {
      await fn();
      setAsking(false);
      setPw("");
      notifySync();
      load();
    } catch (e) {
      setErr(String(e));
      load();
    } finally {
      setBusy(false);
    }
  }

  const missing = check?.state === "missing";
  return (
    <AnimatePresence>
      {check && (
        <Overlay key="seal" label={t("설정 변조 위험", "Settings tampering risk")}>
          <p className="text-md font-semibold leading-relaxed">
            <span className="text-[var(--color-danger)]">{t("(변조 위험) ", "(Tampering risk) ")}</span>
            {t("앱 외부에서 앱 설정을 강제로 바꿨습니다.", "The app's settings were changed from outside the app.")}
          </p>
          <p className="mt-3 text-md text-[var(--color-ink-500)]">
            {missing
              ? t(
                  "보호 기록이 지워져 무엇이 바뀌었는지 알 수 없습니다. 지금 값은 다음과 같습니다.",
                  "The protection record was deleted, so we can't tell what changed. The current values are:",
                )
              : t("바뀐 값은 다음과 같습니다.", "Here's what changed.")}
          </p>
          <ul className="mt-2 flex max-h-56 flex-col gap-1.5 overflow-y-auto text-md">
            {check.items.map((it, i) => (
              <li key={i} className="text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] break-all">
                · {it.label}
                {it.after ? (
                  <span className="num text-[var(--color-ink-500)]">
                    {"  "}
                    {it.before ? `${it.before} → ` : ""}
                    <span className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">{it.after}</span>
                  </span>
                ) : null}
              </li>
            ))}
          </ul>
          <p className="mt-4 text-md leading-relaxed text-[var(--color-ink-500)]">
            {missing ? (
              t(
                "닫으면 지금 값을 새 기준으로 삼고, 멈췄던 자율 결제를 다시 엽니다.",
                "Closing makes these values the new baseline and resumes autopay.",
              )
            ) : (
              <>
                {t(
                  "만약 사용자 님이 바꾼 것이 아니라면, 즉시 되돌리기를 눌러 주시기 바랍니다.",
                  "If you didn't make this change, press Restore right away.",
                )}
                <br />
                {t("확인하기 전까지 자율 결제는 멈춥니다.", "Autopay stays paused until you confirm.")}
              </>
            )}
          </p>

          {missing ? (
            <>
              {err && <FieldHint>{err}</FieldHint>}
              <div className="mt-5">
                <button
                  type="button"
                  autoFocus
                  className={cn(primaryBtn, "h-10 w-full")}
                  disabled={busy}
                  onClick={() => void act(() => withUnlock(() => invoke("seal_adopt", { expectedDigest: check.digest ?? null })))}
                >
                  {busy && <Loader2 size={15} className="animate-spin" />}
                  {t("닫기", "Close")}
                </button>
              </div>
            </>
          ) : asking ? (
            <div className="mt-5">
              <PwInput
                value={pw}
                onChange={setPw}
                placeholder={t("지갑 비밀번호", "Wallet password")}
                autoFocus
                disabled={busy}
                onEnter={() => pw && void run("seal_accept", { password: pw, expectedDigest: check.digest ?? null })}
              />
              {err && <FieldHint>{err}</FieldHint>}
              <div className="mt-3 grid grid-cols-2 gap-2">
                <button type="button" className={secondaryBtn} disabled={busy} onClick={() => { setAsking(false); setPw(""); setErr(null); }}>
                  {t("취소", "Cancel")}
                </button>
                <button type="button" className={cn(primaryBtn, "h-10")} disabled={busy || !pw} onClick={() => void run("seal_accept", { password: pw, expectedDigest: check.digest ?? null })}>
                  {busy && <Loader2 size={15} className="animate-spin" />}
                  {t("바뀐 값 사용", "Use new values")}
                </button>
              </div>
            </div>
          ) : (
            <>
              {err && <FieldHint>{err}</FieldHint>}
              <div className="mt-5 grid grid-cols-2 gap-2">
                <button type="button" autoFocus className={cn(primaryBtn, "h-10")} disabled={busy} onClick={() => void act(() => withUnlock(() => invoke("seal_revert")))}>
                  {busy && <Loader2 size={15} className="animate-spin" />}
                  {t("되돌리기", "Restore")}
                </button>
                <button type="button" className={secondaryBtn} disabled={busy} onClick={() => { setAsking(true); setErr(null); }}>
                  {t("바뀐 값 사용", "Use new values")}
                </button>
              </div>
            </>
          )}
        </Overlay>
      )}
    </AnimatePresence>
  );
}

export function UnlockPrompt() {
  const [open, setOpen] = useState(false);
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const resolver = useRef<((ok: boolean) => void) | null>(null);

  useEffect(() => {
    setUnlockAsker(
      () =>
        new Promise<boolean>((resolve) => {
          resolver.current?.(false);
          resolver.current = resolve;
          setPw("");
          setErr(null);
          setOpen(true);
        }),
    );
    return () => {
      setUnlockAsker(null);
      resolver.current?.(false);
    };
  }, []);

  function finish(ok: boolean) {
    setOpen(false);
    setPw("");
    resolver.current?.(ok);
    resolver.current = null;
  }

  async function unlock() {
    if (!pw) return;
    setBusy(true);
    setErr(null);
    try {
      await invoke("unlock_session", { password: pw });
      finish(true);
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <AnimatePresence>
      {open && (
        <Overlay key="unlock" label={t("잠금 해제", "Unlock")}>
          <p className="text-md font-semibold">{t("잠금을 해제하십시오", "Unlock to continue")}</p>
          <p className="mt-2 text-md leading-relaxed text-[var(--color-ink-500)]">
            {t("이 설정을 바꾸려면 비밀번호가 필요합니다.", "Changing this setting needs your password.")}
          </p>
          <div className="mt-4">
            <PwInput value={pw} onChange={setPw} placeholder={t("지갑 비밀번호", "Wallet password")} autoFocus disabled={busy} onEnter={() => void unlock()} />
            {err && <FieldHint>{err}</FieldHint>}
          </div>
          <div className="mt-4 grid grid-cols-2 gap-2">
            <button type="button" className={secondaryBtn} disabled={busy} onClick={() => finish(false)}>
              {t("취소", "Cancel")}
            </button>
            <button type="button" className={cn(primaryBtn, "h-10")} disabled={busy || !pw} onClick={() => void unlock()}>
              {busy && <Loader2 size={15} className="animate-spin" />}
              {t("잠금 해제", "Unlock")}
            </button>
          </div>
        </Overlay>
      )}
    </AnimatePresence>
  );
}
