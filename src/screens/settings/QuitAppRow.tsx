// 설정 왼쪽 목록 맨 아래(큰 창) · 설정 하단(팝오버)의 «부두 종료» 버튼과 확인 팝업.
// 창 닫기(X)는 상시 구동 숨기기이므로, 트레이를 끄고 쓰거나 Windows 환경에서도 앱 UI 안에서 완전히 종료할 수 있게 한다.

import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
import { LogOut } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { modalCard, secondaryBtn } from "@/components/ui";
import type { PaymentRequest } from "@/lib/types";

export function QuitAppRow({
  dirty,
  disabled = false,
  suspended = false,
  variant = "row",
}: {
  dirty: boolean;
  disabled?: boolean;
  suspended?: boolean;
  variant?: "row" | "nav";
}) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [checking, setChecking] = useState(false);
  const [checkFailed, setCheckFailed] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hasApproval, setHasApproval] = useState(false);
  const [hasPendingSend, setHasPendingSend] = useState(false);
  const busyRef = useRef(false);
  const dialogRef = useRef<HTMLDivElement>(null);

  const visible = open && !suspended;
  useFocusTrap(dialogRef, visible);

  // 결제 승인 등 최상위 모달이 뜨면 종료 확인창을 즉시 닫아 우선권을 양보한다.
  useEffect(() => {
    if (suspended && open && !busyRef.current) {
      setOpen(false);
    }
  }, [suspended, open]);

  // 창을 열 때만 1회 오류를 초기화하고 진행 중 승인·미확정 송금을 조회한다(busy 변경으로 error 가 지워지지 않게 분리).
  useEffect(() => {
    if (!open) return;
    let alive = true;
    setError(null);
    setChecking(true);
    setCheckFailed(false);
    setHasApproval(false);
    setHasPendingSend(false);
    void Promise.all([
      invoke<PaymentRequest | null>("get_pending_request")
        .then((req) => ({ ok: true as const, req }))
        .catch(() => ({ ok: false as const, req: null })),
      invoke<boolean>("has_unresolved_sends")
        .then((pending) => ({ ok: true as const, pending }))
        .catch(() => ({ ok: false as const, pending: false })),
    ]).then(([a, s]) => {
      if (!alive) return;
      setHasApproval(a.req !== null);
      setHasPendingSend(s.pending);
      setCheckFailed(!a.ok || !s.ok);
      setChecking(false);
    });
    return () => {
      alive = false;
    };
  }, [open]);

  useEffect(() => {
    if (!visible) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busyRef.current) {
        e.preventDefault();
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [visible]);

  async function confirmQuit() {
    if (disabled || busyRef.current || checking) return;
    if (import.meta.env.BUDU_BROWSER_DEMO) {
      setError(t("웹 체험판에서는 앱을 종료할 수 없습니다.", "The web demo cannot quit the app."));
      return;
    }
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      await invoke("quit_app");
    } catch (e) {
      setError(String(e));
      busyRef.current = false;
      setBusy(false);
    }
  }

  const warnings = dirty || hasApproval || hasPendingSend || checkFailed;

  return (
    <>
      {variant === "nav" ? (
        <button
          type="button"
          disabled={disabled}
          onClick={() => setOpen(true)}
          className={cn(
            "w-full text-left rounded-[10px] px-3 py-2 inline-flex items-center gap-2 text-md transition-colors duration-[var(--duration-fast)]",
            "text-[var(--color-danger)] hover:bg-[var(--color-danger-tint)] disabled:opacity-50 disabled:pointer-events-none",
          )}
        >
          <LogOut size={15} aria-hidden />
          <span>{t("부두 종료", "Quit Budu")}</span>
        </button>
      ) : (
        <div className="flex items-center justify-between px-4 py-3.5">
          <div className="min-w-0 pr-3">
            <p className="text-md">{t("부두 종료", "Quit Budu")}</p>
            <p className="mt-0.5 text-sm leading-snug text-[var(--color-ink-500)]">
              {t(
                "백그라운드 상주까지 포함해 앱을 완전히 종료합니다.",
                "Completely exits the app, including background residency.",
              )}
            </p>
          </div>
          <button
            type="button"
            disabled={disabled}
            onClick={() => setOpen(true)}
            className={cn(
              "shrink-0 h-8 px-3.5 rounded-[var(--radius-pill)] text-sm font-medium inline-flex items-center gap-1.5 transition-colors",
              "text-[var(--color-danger)] bg-[var(--color-danger-tint)] hover:opacity-90 disabled:opacity-50 disabled:pointer-events-none",
            )}
          >
            <LogOut size={13} aria-hidden />
            {t("부두 종료", "Quit Budu")}
          </button>
        </div>
      )}

      {typeof document !== "undefined" &&
        createPortal(
          <AnimatePresence>
            {visible && (
              <motion.div
                key="quit-confirm"
                className="fixed inset-0 z-40 flex items-center justify-center overflow-y-auto p-5 bg-[var(--color-ink-900)]/45 backdrop-blur-[3px]"
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                exit={{ opacity: 0 }}
                onClick={(e) => {
                  if (e.target === e.currentTarget && !busyRef.current) setOpen(false);
                }}
              >
                <div
                  ref={dialogRef}
                  tabIndex={-1}
                  role="alertdialog"
                  aria-modal="true"
                  aria-labelledby="quit-dialog-title"
                  className={cn(modalCard, "max-w-sm px-6 py-6 outline-none")}
                >
                  <h3 id="quit-dialog-title" className="text-md font-semibold">
                    {t("부두를 완전히 종료할까요?", "Quit Budu completely?")}
                  </h3>
                  <p className="mt-2 text-sm leading-relaxed text-[var(--color-ink-500)]">
                    {t(
                      "종료하면 AI 결제 요청을 받을 수 없고 열려 있는 자율 결제·프로젝트 예산이 잠깁니다.",
                      "You will stop receiving AI payment requests, and any active autopay session or project budget will lock.",
                    )}
                  </p>
                  {checking && (
                    <p className="mt-3 text-sm text-[var(--color-ink-500)]">
                      {t("진행 중인 결제·송금 상태를 확인하는 중입니다…", "Checking active payments and transfers…")}
                    </p>
                  )}
                  {!checking && warnings && (
                    <ul className="mt-3 space-y-1 rounded-[var(--radius-card)] bg-[var(--color-danger-tint)] px-3.5 py-2.5 text-sm leading-snug text-[var(--color-danger)]">
                      {dirty && (
                        <li>
                          {t(
                            "저장하지 않은 설정 변경이 사라집니다.",
                            "Unsaved settings changes will be lost.",
                          )}
                        </li>
                      )}
                      {hasApproval && (
                        <li>
                          {t(
                            "승인을 기다리는 결제 요청이 있습니다.",
                            "A payment request is waiting for your approval.",
                          )}
                        </li>
                      )}
                      {hasPendingSend && (
                        <li>
                          {t(
                            "최종 확정을 기다리는 송금이 있습니다. 다시 실행한 뒤 해당 계정·네트워크의 «보내기» 창을 열면 결과를 이어서 확인합니다.",
                            "A transfer is still awaiting final confirmation. After reopening Budu, open Send on that account and network to resume checking.",
                          )}
                        </li>
                      )}
                      {checkFailed && (
                        <li>
                          {t(
                            "진행 중인 결제·송금 상태를 확인하지 못했습니다. 확인 후 종료하십시오.",
                            "Couldn't check pending payments or transfers. Verify before quitting.",
                          )}
                        </li>
                      )}
                    </ul>
                  )}
                  {error && <p className="mt-3 text-sm text-[var(--color-danger)] break-words">{error}</p>}
                  <div className="mt-5 grid grid-cols-2 gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => setOpen(false)}
                      className={secondaryBtn}
                    >
                      {t("취소", "Cancel")}
                    </button>
                    <button
                      type="button"
                      disabled={disabled || busy || checking}
                      onClick={() => void confirmQuit()}
                      className={cn(
                        "h-11 rounded-[var(--radius-pill)] text-md font-semibold transition-colors disabled:opacity-50",
                        "bg-[var(--color-danger)] text-[var(--color-danger-fg)] hover:bg-[var(--color-danger-active)]",
                      )}
                    >
                      {t("종료", "Quit")}
                    </button>
                  </div>
                </div>
              </motion.div>
            )}
          </AnimatePresence>,
          document.body,
        )}
    </>
  );
}
