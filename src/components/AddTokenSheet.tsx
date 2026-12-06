// 토큰 추가 시트 — 메인넷 주요 스테이블코인 빠른 추가 + SPL / Token-2022 민트 주소 직접 입력.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { Check, Loader2, Plus } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { MAINNET_STABLE_PRESETS, type TokenPreset } from "@/lib/tokens";
import { shortenAddress } from "@/lib/format";
import { useFocusTrap } from "@/lib/useFocusTrap";
import type { CustomToken } from "@/lib/types";
import { CloseButton, modalCard, modalOverlay, primaryBtn, secondaryBtn } from "@/components/ui";
import { hairline, ink, muted } from "@/components/win";

export function AddTokenSheet({
  existingMints,
  suspended = false,
  onAdded,
  onClose,
}: {
  existingMints: Set<string>;
  suspended?: boolean;
  onAdded: () => void;
  onClose: () => void;
}) {
  const chain = useChain();
  const [mint, setMint] = useState("");
  const [symbol, setSymbol] = useState("");
  const [name, setName] = useState("");
  const [busyMint, setBusyMint] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const busyRef = useRef(false);
  const dialogRef = useRef<HTMLElement>(null);
  const openedChainRef = useRef(chain.id);

  useFocusTrap(dialogRef, !suspended);

  useEffect(() => {
    if (openedChainRef.current !== chain.id) {
      openedChainRef.current = chain.id;
      setError(null);
    }
  }, [chain.id]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (suspended || e.key !== "Escape" || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
      if (busyRef.current) return;
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [suspended, onClose]);

  async function submit(targetMint: string, targetSymbol: string, targetName: string, key: string) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusyMint(key);
    setError(null);
    try {
      await invoke<CustomToken[]>("add_custom_token", {
        mint: targetMint,
        symbol: targetSymbol,
        name: targetName,
      });
      onAdded();
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      busyRef.current = false;
      setBusyMint(null);
    }
  }

  function addPreset(p: TokenPreset) {
    void submit(p.mint, p.symbol, p.name, p.mint);
  }

  function onCustomSubmit(e: React.FormEvent) {
    e.preventDefault();
    void submit(mint, symbol, name, "custom");
  }

  const inputCls = cn(
    "w-full rounded-[10px] px-3 py-2 text-md outline-none transition-colors",
    "bg-[var(--color-ivory-100)] text-[var(--color-ink-900)] placeholder:text-[var(--color-ink-300)]",
    "shadow-[inset_0_0_0_1px_var(--color-ivory-300)] focus:shadow-[inset_0_0_0_1.5px_var(--color-ink-700)]",
    "dark:bg-[var(--color-night-800)] dark:text-[var(--color-night-ink)]",
    "dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] dark:focus:shadow-[inset_0_0_0_1.5px_var(--color-night-ink-soft)]",
  );

  return (
    <motion.div
      className={modalOverlay}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      onClick={(e) => {
        if (e.target === e.currentTarget && !busyRef.current) onClose();
      }}
    >
      <section
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={t("토큰 추가", "Add token")}
        className={cn(modalCard, "w-full max-w-[440px] px-6 py-6 outline-none")}
      >
        <div className="flex items-start justify-between gap-3">
          <div>
            <h2 className={cn("text-lg font-semibold leading-tight", ink)}>{t("토큰 추가", "Add token")}</h2>
            <p className={cn("mt-1 text-sm", muted)}>
              {t(
                `${chain.name}에서 잔액을 볼 토큰을 추가합니다.`,
                `Add a token to track on ${chain.name}.`,
              )}
            </p>
          </div>
          <CloseButton onClose={() => !busyRef.current && onClose()} />
        </div>

        {/* 메인넷 공식 스테이블코인 빠른 추가 */}
        {!chain.testnet && (
          <div className="mt-5">
            <div className={cn("text-sm font-semibold mb-2", muted)}>
              {t("자주 쓰는 스테이블코인", "Popular stablecoins")}
            </div>
            <div className={cn("divide-y rounded-[12px] border overflow-hidden", hairline)}>
              {MAINNET_STABLE_PRESETS.map((p) => {
                const added = existingMints.has(p.mint);
                const loading = busyMint === p.mint;
                return (
                  <div key={p.mint} className="flex items-center justify-between gap-3 px-3.5 py-2.5">
                    <div className="min-w-0">
                      <div className="flex items-baseline gap-2">
                        <span className={cn("text-md font-semibold", ink)}>{p.symbol}</span>
                        <span className={cn("text-sm truncate", muted)}>{p.name}</span>
                      </div>
                      <span className={cn("block font-mono text-sm", muted)}>{shortenAddress(p.mint)}</span>
                    </div>
                    <button
                      type="button"
                      disabled={added || busyMint !== null}
                      onClick={() => addPreset(p)}
                      className={cn(
                        "shrink-0 inline-flex items-center gap-1 h-8 px-3 rounded-full text-sm font-semibold transition-colors",
                        added
                          ? "text-[var(--color-ok)] bg-[var(--color-ok-tint)]"
                          : "bg-[var(--color-ivory-200)] text-[var(--color-ink-700)] hover:text-[var(--color-ink-900)] dark:bg-[var(--color-night-700)] dark:text-[var(--color-night-ink-soft)] disabled:opacity-50",
                      )}
                    >
                      {loading ? (
                        <Loader2 size={13} className="animate-spin" />
                      ) : added ? (
                        <>
                          <Check size={13} />
                          {t("추가됨", "Added")}
                        </>
                      ) : (
                        <>
                          <Plus size={13} />
                          {t("추가", "Add")}
                        </>
                      )}
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* 직접 민트 주소 입력 */}
        <form onSubmit={onCustomSubmit} className="mt-5 flex flex-col gap-3">
          <div className={cn("text-sm font-semibold", muted)}>
            {t("토큰 주소 직접 입력", "Add by mint address")}
          </div>
          <div>
            <label className={cn("block text-sm mb-1", muted)} htmlFor="token-mint">
              {t("토큰 주소 (mint)", "Token address (mint)")}
            </label>
            <input
              id="token-mint"
              type="text"
              value={mint}
              onChange={(e) => setMint(e.target.value)}
              placeholder={t("솔라나 민트 주소 붙여넣기", "Paste Solana mint address")}
              disabled={busyMint !== null}
              className={cn(inputCls, "font-mono text-sm")}
            />
          </div>
          <div className="grid grid-cols-2 gap-2.5">
            <div>
              <label className={cn("block text-sm mb-1", muted)} htmlFor="token-symbol">
                {t("기호 (필수)", "Symbol (required)")}
              </label>
              <input
                id="token-symbol"
                type="text"
                value={symbol}
                onChange={(e) => setSymbol(e.target.value)}
                placeholder="USDT"
                maxLength={16}
                disabled={busyMint !== null}
                className={inputCls}
              />
            </div>
            <div>
              <label className={cn("block text-sm mb-1", muted)} htmlFor="token-name">
                {t("이름 (선택)", "Name (optional)")}
              </label>
              <input
                id="token-name"
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Tether USD"
                maxLength={40}
                disabled={busyMint !== null}
                className={inputCls}
              />
            </div>
          </div>

          {error && <p className="text-sm text-[var(--color-danger)] leading-relaxed">{error}</p>}

          <div className="mt-2 grid grid-cols-2 gap-2">
            <button
              type="button"
              disabled={busyMint !== null}
              onClick={onClose}
              className={secondaryBtn}
            >
              {t("취소", "Cancel")}
            </button>
            <button
              type="submit"
              disabled={busyMint !== null || !mint.trim() || !symbol.trim()}
              className={primaryBtn}
            >
              {busyMint === "custom" ? (
                <span className="inline-flex items-center justify-center gap-1.5">
                  <Loader2 size={14} className="animate-spin" />
                  {t("확인 중", "Checking")}
                </span>
              ) : (
                t("추가", "Add")
              )}
            </button>
          </div>
        </form>
      </section>
    </motion.div>
  );
}
