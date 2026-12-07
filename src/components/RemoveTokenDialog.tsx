// 토큰 제거 확인 팝업 — 홈 토큰 목록·토큰 추가 시트 공용.
// 포커스 트랩 · Escape 닫기 · 상위 모달(결제 승인 등) 양보 · 닫힘 시 원 버튼 포커스 복원을 한 곳에서 보장한다.

import { useEffect, useRef } from "react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { modalCard, modalOverlay, secondaryBtn } from "@/components/ui";
import { ink, muted } from "@/components/win";

export function RemoveTokenDialog({
  symbol,
  busy = false,
  suspended = false,
  opener,
  onCancel,
  onConfirm,
}: {
  symbol: string;
  busy?: boolean;
  suspended?: boolean;
  opener?: HTMLElement | null;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const openerRef = useRef<HTMLElement | null>(opener ?? null);

  useFocusTrap(dialogRef, !suspended);

  useEffect(() => {
    return () => {
      openerRef.current?.focus();
    };
  }, []);

  useEffect(() => {
    if (suspended) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
      if (busy) return;
      e.preventDefault();
      e.stopPropagation();
      onCancel();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [suspended, busy, onCancel]);

  return (
    <div
      className={modalOverlay}
      onClick={(e) => {
        if (e.target === e.currentTarget && !busy) onCancel();
      }}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        className={cn(modalCard, "px-6 py-6 outline-none")}
        role="alertdialog"
        aria-modal="true"
        aria-label={t("제거할까요?", "Remove token?")}
      >
        <p className={cn("text-md font-semibold", ink)}>{t("제거할까요?", "Remove token?")}</p>
        <p className={cn("mt-2 text-md leading-relaxed", muted)}>
          {t(
            `${symbol} 토큰을 홈 목록에서 제거합니다. 보유 중인 자산에는 영향이 없습니다.`,
            `Remove ${symbol} from your token list. Your on-chain balance is unaffected.`,
          )}
        </p>
        <div className="mt-5 grid grid-cols-2 gap-2">
          <button type="button" autoFocus disabled={busy} className={secondaryBtn} onClick={onCancel}>
            {t("취소", "Cancel")}
          </button>
          <button
            type="button"
            disabled={busy}
            className={cn(secondaryBtn, "text-[var(--color-danger)] font-semibold")}
            onClick={onConfirm}
          >
            {t("제거하기", "Remove")}
          </button>
        </div>
      </div>
    </div>
  );
}
