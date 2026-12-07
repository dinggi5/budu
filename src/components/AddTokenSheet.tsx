// 토큰 추가 시트 — 기본 토큰(SOL·USDC) · 대표 스테이블코인(USDT 등) · 사용자 추가 토큰 관리 + 민트 주소 직접 입력.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { Check, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { DEFAULT_TOKENS, MAINNET_STABLE_PRESETS, type TokenPreset } from "@/lib/tokens";
import { shortenAddress } from "@/lib/format";
import { useFocusTrap } from "@/lib/useFocusTrap";
import type { CustomToken } from "@/lib/types";
import { RemoveTokenDialog } from "@/components/RemoveTokenDialog";
import { TokenIcon } from "@/components/TokenIcon";
import { CloseButton, modalCard, modalOverlay, primaryBtn, secondaryBtn } from "@/components/ui";
import { ink, muted } from "@/components/win";

export function AddTokenSheet({
  customTokens,
  suspended = false,
  onAdded,
  onClose,
}: {
  customTokens: CustomToken[];
  suspended?: boolean;
  onAdded: () => void;
  onClose: () => void;
}) {
  const chain = useChain();
  const [mint, setMint] = useState("");
  const [symbol, setSymbol] = useState("");
  const [name, setName] = useState("");
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirmRemove, setConfirmRemove] = useState<{
    mint: string;
    symbol: string;
    opener: HTMLElement | null;
  } | null>(null);
  const busyRef = useRef(false);
  const dialogRef = useRef<HTMLElement>(null);
  const openedChainRef = useRef(chain.id);

  // 제거 확인창이 떠 있을 때는 하위 시트 포커스 트랩을 쉬어 확인창 안으로만 포커스를 가둔다.
  useFocusTrap(dialogRef, !suspended && !confirmRemove);

  useEffect(() => {
    if (openedChainRef.current !== chain.id) {
      openedChainRef.current = chain.id;
      setError(null);
      setConfirmRemove(null);
    }
  }, [chain.id]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (suspended || e.key !== "Escape" || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
      if (busyRef.current) return;
      if (confirmRemove) {
        setConfirmRemove(null);
        return;
      }
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [suspended, confirmRemove, onClose]);

  const existingMints = new Set(customTokens.map((tok) => tok.mint));
  const presetMints = new Set(chain.testnet ? [] : MAINNET_STABLE_PRESETS.map((p) => p.mint));
  const extraCustomTokens = customTokens.filter((tok) => !presetMints.has(tok.mint));

  async function addToken(targetMint: string, targetSymbol: string, targetName: string, key: string, clearForm = false) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusyKey(key);
    setError(null);
    try {
      await invoke<CustomToken[]>("add_custom_token", {
        mint: targetMint,
        symbol: targetSymbol,
        name: targetName,
        expectedChainId: chain.id,
      });
      if (clearForm) {
        setMint("");
        setSymbol("");
        setName("");
      }
      onAdded();
    } catch (e) {
      setError(String(e));
    } finally {
      busyRef.current = false;
      setBusyKey(null);
    }
  }

  async function removeToken(targetMint: string) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusyKey(`rm:${targetMint}`);
    setError(null);
    setConfirmRemove(null);
    try {
      await invoke<CustomToken[]>("remove_custom_token", {
        mint: targetMint,
        expectedChainId: chain.id,
      });
      onAdded();
    } catch (e) {
      setError(String(e));
    } finally {
      busyRef.current = false;
      setBusyKey(null);
    }
  }

  function addPreset(p: TokenPreset) {
    void addToken(p.mint, p.symbol, p.name, p.mint);
  }

  function onCustomSubmit(e: React.FormEvent) {
    e.preventDefault();
    void addToken(mint, symbol, name, "custom", true);
  }

  const inputCls = cn(
    "w-full rounded-[10px] px-3 py-2 text-md outline-none transition-colors",
    "bg-[var(--color-ivory-100)] text-[var(--color-ink-900)] placeholder:text-[var(--color-ink-300)]",
    "shadow-[inset_0_0_0_1px_var(--color-ivory-300)] focus:shadow-[inset_0_0_0_1.5px_var(--color-ink-700)]",
    "dark:bg-[var(--color-night-800)] dark:text-[var(--color-night-ink)]",
    "dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] dark:focus:shadow-[inset_0_0_0_1.5px_var(--color-night-ink-soft)]",
  );

  const addBtnCls = cn(
    "shrink-0 inline-flex items-center justify-center gap-1 h-8 px-3.5 rounded-full text-sm font-semibold transition-opacity",
    "bg-[var(--color-ink-900)] text-[var(--color-ivory-50)] hover:opacity-90",
    "dark:bg-[var(--color-night-ink)] dark:text-[var(--color-night-900)]",
    "disabled:opacity-40",
  );

  return (
    <motion.div
      className={modalOverlay}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      onClick={(e) => {
        if (e.target === e.currentTarget && !busyRef.current && !confirmRemove) onClose();
      }}
    >
      <section
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={t("토큰 추가", "Add token")}
        className={cn(modalCard, "relative w-full max-w-[440px] max-h-[85vh] overflow-y-auto px-6 py-6 outline-none")}
      >
        <div className="flex items-start justify-between gap-3">
          <div>
            <h2 className={cn("text-lg font-semibold leading-tight", ink)}>{t("토큰 추가", "Add token")}</h2>
            <p className={cn("mt-1 text-sm", muted)}>
              {t(`${chain.name}에서 잔액을 볼 토큰을 관리합니다.`, `Manage tokens tracked on ${chain.name}.`)}
            </p>
          </div>
          <CloseButton onClose={() => !busyRef.current && onClose()} />
        </div>

        {/* 기본 토큰(SOL·USDC) + 대표 스테이블코인(USDT 등) + 사용자 추가 토큰 */}
        <div className="mt-5 flex flex-col gap-1">
          {DEFAULT_TOKENS.map((tok) => (
            <div key={tok.symbol} className="flex items-center justify-between gap-3 py-2">
              <div className="min-w-0 flex items-center gap-2.5">
                <TokenIcon symbol={tok.symbol} official />
                <span className={cn("text-md font-semibold", ink)}>{tok.symbol}</span>
              </div>
              <span className="shrink-0 inline-flex items-center gap-1 text-sm font-semibold text-[var(--color-ok)]">
                <Check size={13} aria-hidden />
                {t("추가 완료", "Added")}
              </span>
            </div>
          ))}

          {!chain.testnet &&
            MAINNET_STABLE_PRESETS.map((p) => {
              const added = existingMints.has(p.mint);
              const adding = busyKey === p.mint;
              const removing = busyKey === `rm:${p.mint}`;
              return (
                <div key={p.mint} className="flex items-center justify-between gap-3 py-2">
                  <div className="min-w-0 flex items-center gap-2.5">
                    <TokenIcon symbol={p.symbol} official />
                    <div className="min-w-0">
                      <span className={cn("block text-md font-semibold leading-tight", ink)}>{p.symbol}</span>
                      <span className={cn("block font-mono text-sm", muted)}>{shortenAddress(p.mint)}</span>
                    </div>
                  </div>
                  {added ? (
                    <div className="shrink-0 flex items-center gap-3">
                      <span className="inline-flex items-center gap-1 text-sm font-semibold text-[var(--color-ok)]">
                        <Check size={13} aria-hidden />
                        {t("추가 완료", "Added")}
                      </span>
                      <button
                        type="button"
                        disabled={busyKey !== null}
                        onClick={(e) => setConfirmRemove({ mint: p.mint, symbol: p.symbol, opener: e.currentTarget })}
                        className="text-sm font-semibold text-[var(--color-danger)] hover:underline underline-offset-2 disabled:opacity-40"
                      >
                        {removing ? <Loader2 size={13} className="animate-spin" /> : t("제거하기", "Remove")}
                      </button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      disabled={busyKey !== null}
                      onClick={() => addPreset(p)}
                      className={addBtnCls}
                    >
                      {adding ? <Loader2 size={13} className="animate-spin" /> : t("추가하기", "Add")}
                    </button>
                  )}
                </div>
              );
            })}

          {extraCustomTokens.map((tok) => {
            const removing = busyKey === `rm:${tok.mint}`;
            return (
              <div key={tok.mint} className="flex items-center justify-between gap-3 py-2">
                <div className="min-w-0 flex items-center gap-2.5">
                  <TokenIcon symbol={tok.symbol} />
                  <div className="min-w-0">
                    <span className={cn("block text-md font-semibold leading-tight truncate", ink)}>{tok.symbol}</span>
                    <span className={cn("block font-mono text-sm", muted)}>{shortenAddress(tok.mint)}</span>
                  </div>
                </div>
                <div className="shrink-0 flex items-center gap-3">
                  <span className="inline-flex items-center gap-1 text-sm font-semibold text-[var(--color-ok)]">
                    <Check size={13} aria-hidden />
                    {t("추가 완료", "Added")}
                  </span>
                  <button
                    type="button"
                    disabled={busyKey !== null}
                    onClick={(e) => setConfirmRemove({ mint: tok.mint, symbol: tok.symbol, opener: e.currentTarget })}
                    className="text-sm font-semibold text-[var(--color-danger)] hover:underline underline-offset-2 disabled:opacity-40"
                  >
                    {removing ? <Loader2 size={13} className="animate-spin" /> : t("제거하기", "Remove")}
                  </button>
                </div>
              </div>
            );
          })}
        </div>

        {/* 직접 민트 주소 입력 */}
        <form onSubmit={onCustomSubmit} className="mt-6 flex flex-col gap-3">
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
              disabled={busyKey !== null}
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
                disabled={busyKey !== null}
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
                disabled={busyKey !== null}
                className={inputCls}
              />
            </div>
          </div>

          {error && <p className="text-sm text-[var(--color-danger)] leading-relaxed">{error}</p>}

          <div className="mt-2 grid grid-cols-2 gap-2">
            <button
              type="button"
              disabled={busyKey !== null}
              onClick={onClose}
              className={secondaryBtn}
            >
              {t("닫기", "Close")}
            </button>
            <button
              type="submit"
              disabled={busyKey !== null || !mint.trim() || !symbol.trim()}
              className={primaryBtn}
            >
              {busyKey === "custom" ? (
                <span className="inline-flex items-center justify-center gap-1.5">
                  <Loader2 size={14} className="animate-spin" />
                  {t("확인 중", "Checking")}
                </span>
              ) : (
                t("추가하기", "Add")
              )}
            </button>
          </div>
        </form>

        {/* 제거 확인 팝업 */}
        {confirmRemove && (
          <RemoveTokenDialog
            symbol={confirmRemove.symbol}
            busy={busyKey !== null}
            suspended={suspended}
            opener={confirmRemove.opener}
            onCancel={() => setConfirmRemove(null)}
            onConfirm={() => void removeToken(confirmRemove.mint)}
          />
        )}
      </section>
    </motion.div>
  );
}
