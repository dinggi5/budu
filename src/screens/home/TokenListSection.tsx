import { ChevronDown, ChevronRight, Plus, X } from "lucide-react";
import { cn } from "@/lib/cn";
import { fmtExact } from "@/lib/format";
import { t } from "@/lib/i18n";
import { isZeroBalance } from "@/lib/tokens";
import { MASK, usePrivacy } from "@/lib/privacy";
import { hairline, ink, muted, usePref } from "@/components/win";
import type { CustomToken } from "@/lib/types";

export function TokenListSection({
  sol,
  usdc,
  tokens,
  balancesByMint,
  onAdd,
  onRemove,
}: {
  sol: string | undefined;
  usdc: string | undefined;
  tokens: CustomToken[];
  balancesByMint: Record<string, string>;
  onAdd: () => void;
  onRemove: (mint: string) => void;
}) {
  const [openPref, setOpenPref] = usePref<"0" | "1">("tokensOpen", "0");
  const [hideZeroPref, setHideZeroPref] = usePref<"0" | "1">("hideZeroTokens", "0");
  const open = openPref === "1";
  const hideZero = hideZeroPref === "1";

  // 잔액을 아직 못 읽은 토큰(undefined)은 0 으로 오인해 숨기지 않는다.
  const visibleCustom = hideZero
    ? tokens.filter((tok) => {
        const b = balancesByMint[tok.mint];
        return b === undefined || !isZeroBalance(b);
      })
    : tokens;
  const hiddenCount = tokens.length - visibleCustom.length;

  return (
    <div className={cn("border-t pt-4", hairline)}>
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
          <span className={cn("num text-sm font-normal", muted)}>({2 + tokens.length})</span>
        </button>
        <button
          type="button"
          onClick={onAdd}
          className={cn(
            "inline-flex items-center gap-1 h-7 px-2.5 rounded-full text-sm font-semibold transition-colors",
            "text-[var(--color-ink-700)] hover:bg-[var(--color-ivory-200)] hover:text-[var(--color-ink-900)]",
            "dark:text-[var(--color-night-ink-soft)] dark:hover:bg-[var(--color-night-700)] dark:hover:text-[var(--color-night-ink)]",
          )}
        >
          <Plus size={13} aria-hidden />
          {t("토큰 추가", "Add token")}
        </button>
      </div>

      {open && (
        <div className="mt-3 flex flex-col gap-2">
          {/* 기본 토큰(SOL · USDC)은 잔액이 0이어도 항상 표시 */}
          <div className={cn("divide-y", hairline)}>
            <TokenRow symbol="SOL" name="Solana" amount={sol} />
            <TokenRow symbol="USDC" name="USD Coin" amount={usdc} />
            {visibleCustom.map((tok) => (
              <TokenRow
                key={tok.mint}
                symbol={tok.symbol}
                name={tok.name}
                amount={balancesByMint[tok.mint]}
                onRemove={() => onRemove(tok.mint)}
              />
            ))}
          </div>

          <div className="pt-1 flex items-center justify-between gap-2">
            <label className={cn("inline-flex items-center gap-2 text-sm cursor-pointer select-none", muted)}>
              <input
                type="checkbox"
                checked={hideZero}
                onChange={(e) => setHideZeroPref(e.target.checked ? "1" : "0")}
                className="accent-[var(--color-ink-700)]"
              />
              <span>{t("잔액 0 토큰 숨기기", "Hide zero-balance tokens")}</span>
            </label>
            {hiddenCount > 0 && (
              <span className={cn("text-sm", muted)}>
                {t(`${hiddenCount}개 숨김`, `${hiddenCount} hidden`)}
              </span>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

function TokenRow({
  symbol,
  name,
  amount,
  onRemove,
}: {
  symbol: string;
  name: string;
  amount: string | undefined;
  onRemove?: () => void;
}) {
  const { hideBalances } = usePrivacy();
  return (
    <div className="flex items-center justify-between gap-3 py-2.5">
      <div className="min-w-0 flex items-baseline gap-2">
        <span className={cn("text-md font-semibold", ink)}>{symbol}</span>
        {name && name !== symbol && <span className={cn("text-sm truncate", muted)}>{name}</span>}
      </div>
      <div className="shrink-0 flex items-center gap-2">
        <span className={cn("num text-md", ink)}>{hideBalances ? MASK : amount != null ? fmtExact(amount) : "—"}</span>
        {onRemove && (
          <button
            type="button"
            onClick={onRemove}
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
