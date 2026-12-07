import { useEffect, useState } from "react";
import { ChevronDown, ChevronRight, Plus, X } from "lucide-react";
import { FiatNote } from "@/components/FiatNote";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { isOfficialPresetMint, isOfficialSymbol, isZeroBalance, useHideZeroTokens } from "@/lib/tokens";
import { MASK, usePrivacy } from "@/lib/privacy";
import { RemoveTokenDialog } from "@/components/RemoveTokenDialog";
import { TokenIcon } from "@/components/TokenIcon";
import { ink, muted, usePref } from "@/components/win";
import type { CustomToken } from "@/lib/types";

export function TokenListSection({
  sol,
  usdc,
  tokens,
  balancesByMint,
  suspended = false,
  onAdd,
  onRemove,
}: {
  sol: string | undefined;
  usdc: string | undefined;
  tokens: CustomToken[];
  balancesByMint: Record<string, string>;
  suspended?: boolean;
  onAdd: () => void;
  onRemove: (mint: string, expectedChainId: number) => void;
}) {
  const chain = useChain();
  const [openPref, setOpenPref] = usePref<"0" | "1">("tokensOpen", "0");
  const [hideZero] = useHideZeroTokens();
  const [confirmRemove, setConfirmRemove] = useState<{
    tok: CustomToken;
    chainId: number;
    opener: HTMLElement | null;
  } | null>(null);
  const open = openPref === "1";

  // 확인창이 열린 사이 체인이 바뀌면 즉시 닫아 다른 체인의 토큰이 지워지지 않게 한다.
  useEffect(() => {
    if (confirmRemove && confirmRemove.chainId !== chain.id) {
      setConfirmRemove(null);
    }
  }, [chain.id, confirmRemove]);

  // 잔액을 아직 못 읽은 토큰(undefined)은 0 으로 오인해 숨기지 않는다.
  const visibleCustom = hideZero
    ? tokens.filter((tok) => {
        const b = balancesByMint[tok.mint];
        return b === undefined || !isZeroBalance(b);
      })
    : tokens;

  return (
    <div className="pt-2">
      <div className="flex items-center justify-between gap-2">
        <button
          type="button"
          onClick={() => setOpenPref(open ? "0" : "1")}
          aria-expanded={open}
          className={cn(
            "inline-flex items-center gap-1.5 text-md font-semibold transition-colors",
            "text-[var(--color-ink-700)] hover:text-[var(--color-ink-900)]",
            "dark:text-[var(--color-night-ink-soft)] dark:hover:text-[var(--color-night-ink)]",
          )}
        >
          {open ? <ChevronDown size={15} aria-hidden /> : <ChevronRight size={15} aria-hidden />}
          <span>{t("토큰 목록", "Tokens")}</span>
        </button>
        <button
          type="button"
          onClick={onAdd}
          className={cn(
            "inline-flex items-center gap-1 h-7 px-3 rounded-full text-sm font-semibold transition-colors",
            "bg-[var(--color-ok)] text-[var(--color-ok-fg)] hover:bg-[var(--color-ok-hover)]",
          )}
        >
          <Plus size={13} aria-hidden />
          {t("토큰 추가", "Add token")}
        </button>
      </div>

      {open && (
        <div className="mt-3 flex flex-col gap-1">
          {/* 기본 토큰(SOL · USDC)은 잔액이 0이어도 항상 표시 */}
          <TokenRow symbol="SOL" official amount={sol} fiat="SOL" />
          <TokenRow symbol="USDC" official amount={usdc} fiat="USDC" />
          {visibleCustom.map((tok) => {
            const official = isOfficialPresetMint(chain.id, tok.mint, tok.symbol);
            return (
              <TokenRow
                key={tok.mint}
                symbol={tok.symbol}
                official={official}
                mintHint={!official && isOfficialSymbol(tok.symbol) ? shortenAddress(tok.mint) : undefined}
                amount={balancesByMint[tok.mint]}
                onRemove={(el) => setConfirmRemove({ tok, chainId: chain.id, opener: el })}
              />
            );
          })}
        </div>
      )}

      {confirmRemove && (
        <RemoveTokenDialog
          symbol={confirmRemove.tok.symbol}
          suspended={suspended}
          opener={confirmRemove.opener}
          onCancel={() => setConfirmRemove(null)}
          onConfirm={() => {
            const { tok, chainId } = confirmRemove;
            setConfirmRemove(null);
            onRemove(tok.mint, chainId);
          }}
        />
      )}
    </div>
  );
}

function TokenRow({
  symbol,
  official = false,
  mintHint,
  amount,
  fiat,
  onRemove,
}: {
  symbol: string;
  official?: boolean;
  /** 비공식 사용자 민트가 공식 심볼과 겹칠 때 혼동 방지를 위해 축약 민트를 함께 표시한다. */
  mintHint?: string;
  amount: string | undefined;
  /** 시세를 아는 기본 토큰만 — 수량 앞에 표시 통화 어림값을 붙인다. */
  fiat?: "USDC" | "SOL";
  onRemove?: (opener: HTMLElement) => void;
}) {
  const { hideBalances } = usePrivacy();
  return (
    <div className="flex items-center justify-between gap-3 py-2">
      <div className="min-w-0 flex items-center gap-2.5">
        <TokenIcon symbol={symbol} official={official} />
        <span className={cn("text-md font-semibold truncate", ink)}>{symbol}</span>
        {mintHint && <span className={cn("font-mono text-sm shrink-0", muted)}>{mintHint}</span>}
      </div>
      <div className="shrink-0 flex items-center gap-2">
        {fiat && <FiatNote inline symbol={fiat} amount={amount} className="text-sm" />}
        <span className={cn("num text-md", ink)}>{hideBalances ? MASK : amount != null ? fmtExact(amount) : "—"}</span>
        {onRemove && (
          <button
            type="button"
            onClick={(e) => onRemove(e.currentTarget)}
            title={t("목록에서 제거", "Remove from list")}
            aria-label={t(`${symbol} 목록에서 제거`, `Remove ${symbol}`)}
            className="w-6 h-6 grid place-items-center rounded-full text-[var(--color-ink-300)] hover:text-[var(--color-danger)] hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)] transition-colors"
          >
            <X size={13} />
          </button>
        )}
      </div>
    </div>
  );
}
