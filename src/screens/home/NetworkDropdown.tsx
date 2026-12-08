// 홈 눈썹의 네트워크 바로 전환 드롭다운 — 클릭 한 번으로 메인넷·데브넷을 전환한다.

import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, Loader2, Settings as SettingsIcon } from "lucide-react";
import { cn } from "@/lib/cn";
import { CHAINS, useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { ink, inkSoft, muted } from "@/components/win";

export function NetworkDropdown({
  disabled = false,
  settingsBroken = false,
  customRpc = false,
  suspended = false,
  onSwitch,
  onOpenSettings,
}: {
  disabled?: boolean;
  /** 설정 파일이 깨진 상태면 빠른 전환을 막고 설정 화면으로 안내한다. */
  settingsBroken?: boolean;
  /** 현재 체인에 개인 커스텀 RPC 가 지정돼 있으면 전환 전 초기화를 안내한다. */
  customRpc?: boolean;
  /** 결제 승인 등 상위 모달이 뜨면 드롭다운을 즉시 닫는다. */
  suspended?: boolean;
  onSwitch: (chainId: number) => Promise<void>;
  onOpenSettings: () => void;
}) {
  const chain = useChain();
  const [open, setOpen] = useState(false);
  const [busyId, setBusyId] = useState<number | null>(null);
  const [confirmRpcChain, setConfirmRpcChain] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const btnRef = useRef<HTMLButtonElement>(null);
  const busyRef = useRef(false);

  function closeMenu(restoreFocus = false) {
    setOpen(false);
    setError(null);
    setConfirmRpcChain(null);
    if (restoreFocus) btnRef.current?.focus();
  }

  // 상위 모달이 뜨면(전환 완료/실패로 busy 가 풀린 직후 포함) 즉시 닫는다.
  useEffect(() => {
    if (suspended && open && busyId === null) {
      closeMenu(false);
    }
  }, [suspended, open, busyId]);

  // 열리거나 커스텀 RPC 확인에서 복귀·실패해 항목이 다시 활성화되면 활성 체인 항목으로 포커스를 맞춘다.
  useEffect(() => {
    if (!open || confirmRpcChain !== null || busyId !== null) return;
    const items = menuRef.current?.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"], [role="menuitem"]');
    if (!items || items.length === 0) return;
    const activeEl = menuRef.current?.querySelector<HTMLButtonElement>('[aria-checked="true"]');
    (activeEl ?? items[0]).focus();
  }, [open, confirmRpcChain, busyId]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (busyRef.current) return;
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        closeMenu(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown);
    return () => document.removeEventListener("mousedown", onPointerDown);
  }, [open]);

  function onMenuKeyDown(e: React.KeyboardEvent<HTMLDivElement>) {
    if (busyRef.current) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (confirmRpcChain !== null) {
        setConfirmRpcChain(null);
      } else {
        closeMenu(true);
      }
      return;
    }
    const items = Array.from(
      menuRef.current?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [],
    );
    if (items.length === 0) return;
    const idx = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      items[(idx + 1 + items.length) % items.length].focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      items[(idx - 1 + items.length) % items.length].focus();
    } else if (e.key === "Home") {
      e.preventDefault();
      items[0].focus();
    } else if (e.key === "End") {
      e.preventDefault();
      items[items.length - 1].focus();
    }
  }

  async function commitSwitch(id: number) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusyId(id);
    setError(null);
    setConfirmRpcChain(null);
    try {
      await onSwitch(id);
      closeMenu(true);
    } catch (e) {
      setError(String(e));
    } finally {
      busyRef.current = false;
      setBusyId(null);
    }
  }

  function pick(id: number) {
    if (busyRef.current || settingsBroken) return;
    if (id === chain.id) {
      closeMenu(true);
      return;
    }
    if (customRpc) {
      setError(null);
      setConfirmRpcChain(id);
      return;
    }
    void commitSwitch(id);
  }

  return (
    <div
      ref={rootRef}
      className="relative shrink-0"
      onBlur={(e) => {
        if (!open || busyRef.current) return;
        const next = e.relatedTarget as Node | null;
        if (next && !rootRef.current?.contains(next)) {
          closeMenu(false);
        }
      }}
    >
      <button
        ref={btnRef}
        type="button"
        disabled={disabled}
        onClick={() => {
          if (busyRef.current) return;
          if (open) closeMenu(false);
          else {
            setError(null);
            setConfirmRpcChain(null);
            setOpen(true);
          }
        }}
        aria-haspopup="menu"
        aria-expanded={open}
        title={t("네트워크 전환", "Switch network")}
        aria-label={t(`${chain.name} — 네트워크 전환`, `${chain.name} — switch network`)}
        className={cn(
          "inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 -mx-2",
          "transition-colors duration-[var(--duration-fast)] disabled:opacity-50",
          !chain.testnet
            ? "bg-[var(--color-ok)]/10 text-[var(--color-ok)] font-semibold hover:bg-[var(--color-ok)]/15"
            : cn(
                muted,
                "hover:bg-[var(--color-ivory-200)] hover:text-[var(--color-ink-900)]",
                "dark:hover:bg-[var(--color-night-700)] dark:hover:text-[var(--color-night-ink)]",
              ),
        )}
      >
        <span
          aria-hidden
          className={cn(
            "w-1.5 h-1.5 shrink-0 rounded-full",
            !chain.testnet ? "bg-[var(--color-ok)]" : "bg-[var(--color-ink-300)]",
          )}
        />
        <span>{chain.name}</span>
        {busyId !== null ? (
          <Loader2 size={12} className="shrink-0 animate-spin opacity-70" aria-hidden />
        ) : (
          <ChevronDown
            size={13}
            className={cn("shrink-0 opacity-60 transition-transform duration-[var(--duration-fast)]", open && "rotate-180")}
            aria-hidden
          />
        )}
      </button>

      {open && (
        <div
          ref={menuRef}
          role="menu"
          aria-label={t("네트워크 선택", "Choose network")}
          onKeyDown={onMenuKeyDown}
          className={cn(
            "absolute left-0 top-full mt-1.5 z-40 w-60 rounded-[var(--radius-card)] p-1.5",
            "bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-800)]",
            "border border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]",
            "shadow-[var(--shadow-lift)]",
          )}
        >
          {confirmRpcChain !== null ? (
            <div className="p-2 space-y-2.5">
              <p className={cn("text-sm leading-relaxed", inkSoft)}>
                {t(
                  "직접 입력한 개인 RPC 주소가 기본 RPC로 초기화됩니다. 전환할까요?",
                  "Your custom RPC URL will be reset to the default RPC. Switch anyway?",
                )}
              </p>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  autoFocus
                  disabled={busyId !== null}
                  onClick={() => setConfirmRpcChain(null)}
                  className={cn(
                    "flex-1 h-8 rounded-[10px] text-sm transition-colors",
                    "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]",
                    inkSoft,
                  )}
                >
                  {t("취소", "Cancel")}
                </button>
                <button
                  type="button"
                  disabled={busyId !== null}
                  onClick={() => void commitSwitch(confirmRpcChain)}
                  className="flex-1 h-8 rounded-[10px] text-sm font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)] hover:bg-[var(--color-ok-hover)] transition-colors"
                >
                  {t("전환", "Switch")}
                </button>
              </div>
            </div>
          ) : (
            <>
              {CHAINS.map((c) => {
                const active = c.id === chain.id;
                const loading = busyId === c.id;
                const isMainnet = !c.testnet;
                return (
                  <button
                    key={c.id}
                    type="button"
                    role="menuitemradio"
                    aria-checked={active}
                    disabled={busyId !== null || (settingsBroken && !active)}
                    onClick={() => pick(c.id)}
                    className={cn(
                      "w-full flex items-center justify-between gap-2 rounded-[10px] px-3 py-2 text-left transition-colors outline-none",
                      "focus-visible:ring-2 focus-visible:ring-[var(--color-ok)]/40",
                      active
                        ? isMainnet
                          ? "bg-[var(--color-ok)]/10"
                          : "bg-[var(--color-ivory-200)]/80 dark:bg-[var(--color-night-700)]"
                        : "hover:bg-[var(--color-ivory-200)]/60 dark:hover:bg-[var(--color-night-700)]/60",
                      "disabled:opacity-50",
                    )}
                  >
                    <span className="flex items-start gap-2 min-w-0">
                      <span
                        aria-hidden
                        className={cn(
                          "mt-1.5 w-1.5 h-1.5 shrink-0 rounded-full",
                          isMainnet ? "bg-[var(--color-ok)]" : "bg-[var(--color-ink-300)]",
                        )}
                      />
                      <span className="min-w-0">
                        <span
                          className={cn(
                            "block text-md leading-tight",
                            active
                              ? isMainnet
                                ? "text-[var(--color-ok)] font-semibold"
                                : cn(ink, "font-semibold")
                              : inkSoft,
                          )}
                        >
                          {c.name}
                        </span>
                        <span
                          className={cn(
                            "block text-sm",
                            active && isMainnet ? "text-[var(--color-ok)]/80" : muted,
                          )}
                        >
                          {c.testnet ? t("테스트용", "Testnet") : t("실제 자금", "Real funds")}
                        </span>
                      </span>
                    </span>
                    {loading ? (
                      <Loader2
                        size={14}
                        className={cn("shrink-0 animate-spin", isMainnet ? "text-[var(--color-ok)]" : muted)}
                        aria-hidden
                      />
                    ) : active ? (
                      <Check
                        size={14}
                        className={cn("shrink-0", isMainnet ? "text-[var(--color-ok)]" : inkSoft)}
                        aria-hidden
                      />
                    ) : null}
                  </button>
                );
              })}

              {settingsBroken && (
                <p role="alert" className="px-3 py-1.5 text-sm text-[var(--color-danger)] leading-snug">
                  {t(
                    "설정 파일을 먼저 확인한 뒤 전환할 수 있습니다.",
                    "Check Settings to repair your settings file before switching.",
                  )}
                </p>
              )}

              {error && (
                <p role="alert" className="px-3 py-1.5 text-sm text-[var(--color-danger)] leading-snug break-words">
                  {error}
                </p>
              )}
            </>
          )}

          <button
            type="button"
            role="menuitem"
            disabled={busyId !== null}
            onClick={() => {
              closeMenu(false);
              onOpenSettings();
            }}
            className={cn(
              "mt-1 w-full flex items-center gap-2 rounded-[10px] px-3 py-2 text-sm transition-colors outline-none",
              "focus-visible:ring-2 focus-visible:ring-[var(--color-ok)]/40",
              muted,
              "hover:bg-[var(--color-ivory-200)]/60 hover:text-[var(--color-ink-900)]",
              "dark:hover:bg-[var(--color-night-700)]/60 dark:hover:text-[var(--color-night-ink)]",
              "disabled:opacity-50",
            )}
          >
            <SettingsIcon size={13} aria-hidden />
            <span>{t("네트워크 설정…", "Network settings…")}</span>
          </button>
        </div>
      )}
    </div>
  );
}
