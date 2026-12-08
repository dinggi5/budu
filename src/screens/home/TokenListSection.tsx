import { useCallback, useEffect, useRef, useState } from "react";
import { ChevronDown, ChevronRight, Plus, X } from "lucide-react";
import { FiatNote } from "@/components/FiatNote";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { isOfficialPresetMint, isOfficialSymbol, isZeroBalance, MAINNET_STABLE_PRESETS, useHideZeroTokens } from "@/lib/tokens";
import { MASK, usePrivacy } from "@/lib/privacy";
import { useEmptyTokenAccounts, type EmptyAccountsScope } from "@/lib/reclaim";
import { ReclaimSheet } from "@/components/ReclaimSheet";
import { RemoveTokenDialog } from "@/components/RemoveTokenDialog";
import { TokenIcon } from "@/components/TokenIcon";
import { ink, muted, usePref } from "@/components/win";
import type { CustomToken } from "@/lib/types";

export function TokenListSection({
  address,
  sol,
  usdc,
  tokens,
  balancesByMint,
  suspended = false,
  onAdd,
  onRemove,
  onReclaimed,
  onReclaimBusyChange,
}: {
  /** 지금 보고 있는 계정 주소 — 빈 토큰 계정을 이 주소로 찾는다. */
  address: string;
  sol: string | undefined;
  usdc: string | undefined;
  tokens: CustomToken[];
  balancesByMint: Record<string, string>;
  suspended?: boolean;
  onAdd: () => void;
  onRemove: (mint: string, expectedChainId: number) => void;
  /** 빈 토큰 계정을 닫은 뒤 — 잔액을 다시 읽게 한다. */
  onReclaimed: () => void;
  /** 빈 토큰 계정을 닫는 서명이 나가는 동안 true — 그 사이 네트워크 전환을 막게 한다. */
  onReclaimBusyChange?: (busy: boolean) => void;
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
  // 닫으면 SOL 을 돌려받는 빈 토큰 계정 — 목록을 펼쳤을 때만 찾고, 있을 때만 안내를 보인다.
  const [empties, reloadEmpties] = useEmptyTokenAccounts(address, chain.id, open);
  const [reclaim, setReclaim] = useState<EmptyAccountsScope | null>(null);
  const reclaimBusy = useRef(false);
  // 방금 닫기를 요청한 계정 — 체인에 반영되기 전 목록에 다시 떠 같은 계정을 두 번 닫으려 하지 않게 잠시 가린다.
  const [closing, setClosing] = useState<Record<string, number>>({});
  const closable =
    empties && empties.chainId === chain.id && empties.address === address
      ? { ...empties, accounts: empties.accounts.filter((a) => (closing[a.account] ?? 0) <= Date.now()) }
      : null;
  const emptyCount = closable?.accounts.length ?? 0;
  const onReclaimBusy = useCallback(
    (busy: boolean) => {
      reclaimBusy.current = busy;
      onReclaimBusyChange?.(busy);
    },
    [onReclaimBusyChange],
  );

  // 확인창이 열린 사이 체인이 바뀌면 즉시 닫아 다른 체인의 토큰이 지워지지 않게 한다.
  useEffect(() => {
    if (confirmRemove && confirmRemove.chainId !== chain.id) {
      setConfirmRemove(null);
    }
  }, [chain.id, confirmRemove]);
  // 닫기 시트가 열린 사이 네트워크·계정이 바뀌면 닫는다 — 본 목록과 다른 곳에서 서명하지 않게(백엔드도 다시 대조한다).
  // 서명해 보내는 중엔 닫지 않는다 — 결과를 잃지 않게.
  useEffect(() => {
    if (reclaim && !reclaimBusy.current && (reclaim.chainId !== chain.id || reclaim.address !== address)) {
      setReclaim(null);
    }
  }, [chain.id, address, reclaim]);

  const labelOfMint = (mint: string) =>
    tokens.find((tok) => tok.mint === mint)?.symbol ??
    (chain.id === 101 ? MAINNET_STABLE_PRESETS.find((p) => p.mint === mint)?.symbol : undefined) ??
    shortenAddress(mint);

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
            "shrink-0 inline-flex items-center gap-1 h-7 px-2.5 rounded-full text-sm font-medium transition-colors",
            "text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] hover:bg-[var(--color-ivory-200)]",
            "dark:text-[var(--color-night-ink-soft)] dark:hover:text-[var(--color-night-ink)] dark:hover:bg-[var(--color-night-700)]",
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
          {emptyCount > 0 && closable && (
            <button
              type="button"
              onClick={() => setReclaim(closable)}
              className="mt-1 self-start text-sm text-[var(--color-ok)] hover:underline"
            >
              {t(
                `빈 토큰 계정 ${emptyCount}개 닫고 SOL 돌려받기`,
                `Close ${emptyCount} empty token account${emptyCount === 1 ? "" : "s"} and get SOL back`,
              )}
            </button>
          )}
        </div>
      )}

      {reclaim && (
        <ReclaimSheet
          found={reclaim}
          labelOf={labelOfMint}
          suspended={suspended}
          onBusyChange={onReclaimBusy}
          onClose={() => {
            setReclaim(null);
            // 닫을 때마다 다시 읽는다 — «계정 상태가 바뀌었다» 로 거절된 뒤 같은 옛 목록을 다시 열지 않게.
            reloadEmpties();
          }}
          onClosed={(status, accounts) => {
            if (status !== "failed") {
              const until = Date.now() + 120_000;
              setClosing((prev) => ({ ...prev, ...Object.fromEntries(accounts.map((a) => [a, until])) }));
            }
            reloadEmpties();
            onReclaimed();
          }}
        />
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
