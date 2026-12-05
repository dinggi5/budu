// 큰 창의 홈 — «장부». 모든 페이지가 이 화면을 기준으로 맞춘다.
//
// 모양: 왼쪽 64px 아이콘 레일 / 가운데 잔액 숫자 하나(64px) + 게이지 둘(오늘 한도·작업 예산) + 맨 아래 받는 주소 /
// 오른쪽 320px 회색 판 = 작업 패널(열린 작업 + 일지, ledger/JobPanel — 홈에만 있다).
// 카드·테두리를 빼고 숫자와 여백으로 위계를 세운다. 보라는 돈이 걸린 곳(게이지 채움·작업 아이콘)에만.
//
// 데이터는 WalletScreen 이 이미 폴링하는 것을 그대로 받는다. 금액·상태 규칙은 lib/ledger.ts 한 곳.

import {
  ChevronDown,
  ChevronRight,
  Database,
  HelpCircle,
  History,
  Home,
  KeyRound,
  PanelRight,
  Plug,
  Plus,
  QrCode,
  Send,
  RotateCw,
  Settings as SettingsIcon,
  ShieldAlert,
  ShieldCheck,
  X,
} from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { accountName, fmtExact } from "@/lib/format";
import { t } from "@/lib/i18n";
import { balanceText, limitKind, minusDec, money, ratio } from "@/lib/ledger";
import { isZeroBalance } from "@/lib/tokens";
import { JobPanel } from "@/screens/ledger/JobPanel";
import { useSmoothSpin } from "@/components/ui";
import { Gauge, GhostButton, hairline, IconButton, ink, muted, Skel, useDelayed, usePref } from "@/components/win";
import type { Account, AgentStatus, Balances, CustomToken, HistoryEntry, JobView, Settings, SpendView } from "@/lib/types";

// ── 레일 ──────────────────────────────────────────────────────────────────────────────

export type RailPage = "home" | "history" | "sellers" | "connect" | "backup" | "settings" | "help";

/** 큰 창의 왼쪽 레일. 위 = 보는 곳, 아래(빈자리 뒤) = 지갑을 지키는 것(잠금·백업·도움말·설정). */
export function Rail({
  page,
  onPage,
  locked,
  onToggleLock,
  backedUp,
}: {
  page: RailPage;
  onPage: (p: RailPage) => void;
  locked: boolean;
  onToggleLock: () => void;
  backedUp: boolean;
}) {
  return (
    // 위 60px = 신호등 자리. 끌기 띠(App 의 DragStrip, h-8)는 그 안에만 걸친다.
    // 오른쪽 선은 신호등 아래(56px)부터 — 창 맨 위부터 그으면 초록 원 옆을 스쳐 엉성하다.
    <nav className="relative h-screen w-16 shrink-0 flex flex-col items-center gap-1.5 pt-[60px] pb-4">
      <span aria-hidden className="absolute right-0 top-14 bottom-0 w-px bg-[var(--color-ivory-300)] dark:bg-[var(--color-night-700)]" />
      <RailButton on={page === "home"} onClick={() => onPage("home")} label={t("홈", "Home")}>
        <Home size={18} />
      </RailButton>
      <RailButton on={page === "history"} onClick={() => onPage("history")} label={t("결제 내역", "Payments")}>
        <History size={18} />
      </RailButton>
      <RailButton on={page === "sellers"} onClick={() => onPage("sellers")} label={t("데이터 구매처", "Data sources")}>
        <Database size={18} />
      </RailButton>
      <RailButton on={page === "connect"} onClick={() => onPage("connect")} label={t("AI 연결", "Connect AI")}>
        <Plug size={18} />
      </RailButton>
      <div className="flex-1" />
      <RailButton
        on={false}
        onClick={onToggleLock}
        label={
          locked
            ? t("긴급 잠금 해제", "Turn off emergency lock")
            : t("긴급 잠금 (모든 결제 즉시 차단)", "Emergency lock (blocks every payment at once)")
        }
        danger={locked}
      >
        {locked ? <ShieldAlert size={18} /> : <ShieldCheck size={18} />}
      </RailButton>
      <RailButton
        on={page === "backup"}
        onClick={() => onPage("backup")}
        label={t("시드 백업", "Back up your words")}
        dot={!backedUp}
      >
        <KeyRound size={18} />
      </RailButton>
      <RailButton on={page === "help"} onClick={() => onPage("help")} label={t("도움말", "Help")}>
        <HelpCircle size={18} />
      </RailButton>
      <RailButton on={page === "settings"} onClick={() => onPage("settings")} label={t("설정", "Settings")}>
        <SettingsIcon size={18} />
      </RailButton>
    </nav>
  );
}

function RailButton({
  on,
  onClick,
  label,
  danger,
  dot,
  children,
}: {
  on: boolean;
  onClick: () => void;
  label: string;
  danger?: boolean;
  /** 해야 할 일이 남았다(백업 안 함) — 작은 점 하나. */
  dot?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-label={label}
      aria-current={on ? "page" : undefined}
      className={cn(
        "group relative w-10 h-10 rounded-[10px] grid place-items-center transition-colors duration-[var(--duration-fast)]",
        on
          ? "bg-[var(--color-ivory-200)] text-[var(--color-ink-900)] dark:bg-[var(--color-night-700)] dark:text-[var(--color-night-ink)]"
          : "text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]",
        danger && "text-[var(--color-danger)] hover:text-[var(--color-danger-active)]",
      )}
    >
      {children}
      {dot && <span className="absolute top-2 right-2 w-1.5 h-1.5 rounded-full bg-[var(--color-danger)]" aria-hidden />}
      {/* 이름 툴팁 — 브라우저 기본 title 은 늦게 뜨고 WebKit 에선 안 뜰 때도 있어 직접 그린다. */}
      <span
        aria-hidden
        className={cn(
          "pointer-events-none absolute left-full ml-2.5 top-1/2 -translate-y-1/2 z-50 whitespace-nowrap",
          "rounded-[8px] px-2.5 py-1.5 text-sm font-semibold shadow-[var(--shadow-lift)]",
          "bg-[var(--color-ink-900)] text-white dark:bg-[var(--color-night-ink)] dark:text-[var(--color-ink-900)]",
          "opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100 transition-opacity duration-[var(--duration-fast)] group-hover:delay-300",
        )}
      >
        {label}
      </span>
    </button>
  );
}

// ── 홈 ────────────────────────────────────────────────────────────────────────────────

export function WindowHome({
  account,
  onAccounts,
  balances,
  balanceError,
  refreshing,
  onRefresh,
  agent,
  onConnect,
  onNetwork,
  settings,
  spend,
  job,
  onEndJob,
  endedJob,
  onResumeJob,
  history,
  onOpenJob,
  onReceive,
  onSend,
  customTokens,
  tokenBalances,
  onAddToken,
  onRemoveToken,
  panelOpen,
  onPanel,
  notices,
  locked,
}: {
  account: Account;
  onAccounts: () => void;
  balances: Balances | null;
  balanceError: string | null;
  refreshing: boolean;
  onRefresh: () => void;
  agent: AgentStatus;
  onConnect: () => void;
  /** 네트워크 이름을 누르면 설정의 «네트워크» 묶음으로. */
  onNetwork: () => void;
  settings: Settings | null;
  spend: SpendView | null;
  job: JobView | null;
  onEndJob: () => void;
  endedJob: JobView | null;
  onResumeJob: () => void;
  history: HistoryEntry[] | null;
  /** 작업 이름을 누르면 장부의 그 작업으로. */
  onOpenJob: (label: string) => void;
  onReceive: () => void;
  onSend: () => void;
  /** 사용자가 추가한 토큰 목록(디스크 저장분 — 잔액 조회 실패 시에도 표시). */
  customTokens: CustomToken[];
  /** 추가 토큰의 민트별 잔액 문자열(미조회·실패 시 undefined → "—"). */
  tokenBalances: Record<string, string>;
  onAddToken: () => void;
  onRemoveToken: (mint: string) => void;
  /** 오른쪽 작업 패널 — 홈에만 있고, 오른쪽 위 단추로 닫고 연다. */
  panelOpen: boolean;
  onPanel: (open: boolean) => void;
  /** 잠금·백업·자율 결제·설정 고장 띠 — WalletScreen 이 고른 것을 그대로 받는다. */
  notices: React.ReactNode;
  /** 긴급 잠금 — 작업은 살아 있지만 결제가 멈춘다. 「열린 작업 없음」 이라고 쓰면 거짓이다. */
  locked: boolean;
}) {
  // 잔액은 RPC 라 늦을 수 있다 — 150ms 넘게 비어 있을 때만 회색 자리표시.
  const balanceLate = useDelayed(balances == null && !balanceError);
  const chain = useChain();
  const spin = useSmoothSpin(refreshing);
  const spent = spend?.usdc;
  const daily = settings?.daily_usdc?.trim() ?? "";
  const dailyKind = limitKind(settings?.daily_usdc);

  return (
    <div
      className={cn(
        "h-screen min-w-0 flex-1 grid grid-cols-1 overflow-y-auto min-[880px]:overflow-hidden",
        panelOpen && "min-[880px]:grid-cols-[1fr_320px]",
      )}
    >
      {/* 패널 토글 — 열려 있든 닫혀 있든 같은 자리의 네모 단추 하나(장부의 목록 접기와 같은 모양). */}
      <div className="fixed top-3 right-4 z-40">
        <IconButton
          label={panelOpen ? t("프로젝트 패널 닫기", "Hide project panel") : t("프로젝트 패널 열기", "Show project panel")}
          onClick={() => onPanel(!panelOpen)}
        >
          <PanelRight size={16} />
        </IconButton>
      </div>
      <section className="min-w-0 flex flex-col px-8 min-[880px]:px-14 pt-[72px] pb-10 min-[880px]:overflow-y-auto">
        {/* 눈썹 — 지금 어느 계정·어느 체인인지, AI가 붙어 있는지. 잔액보다 먼저 읽혀야 하는 사실. */}
        <div className="flex items-center gap-3 text-md text-[var(--color-ink-500)] min-w-0">
          <button
            type="button"
            onClick={onAccounts}
            aria-haspopup="dialog"
            title={t("계정 전환·이름 변경·추가", "Switch, rename, or add accounts")}
            className={cn(
              // 좌우 -mx-2 — 알약 여백이 글자 사이 간격에 더해지지 않게(눈썹 간격을 고르게).
              "inline-flex items-center gap-1 min-w-0 rounded-full px-2 py-0.5 -mx-2",
              "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]",
              "hover:bg-[var(--color-ivory-200)] hover:text-[var(--color-ink-900)]",
              "dark:hover:bg-[var(--color-night-700)] dark:hover:text-[var(--color-night-ink)]",
              "transition-colors duration-[var(--duration-fast)]",
            )}
          >
            <span className="truncate">{accountName(account)}</span>
            <ChevronDown size={13} className="shrink-0 opacity-60" aria-hidden />
          </button>
          <button
            type="button"
            onClick={onNetwork}
            title={t("네트워크 설정", "Network settings")}
            aria-label={t(`${chain.name} — 네트워크 설정`, `${chain.name} — network settings`)}
            className={cn(
              "shrink-0 hover:underline underline-offset-2",
              !chain.testnet && "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] font-semibold",
            )}
          >
            {chain.name}
          </button>
          <button
            type="button"
            onClick={onConnect}
            className={cn(
              "shrink-0 inline-flex items-center gap-1.5 hover:underline underline-offset-2",
              agent.connected ? "text-[var(--color-ok)]" : "text-[var(--color-ink-500)]",
            )}
          >
            <span
              className={cn("w-1.5 h-1.5 rounded-full", agent.connected ? "bg-[var(--color-ok)]" : "bg-[var(--color-ink-300)]")}
              aria-hidden
            />
            {agent.connected ? agent.client || t("AI 연결됨", "AI connected") : t("AI 연결 안 됨", "AI not connected")}
          </button>
        </div>

        {/* 잔액 — 이 화면의 주인공 하나. */}
        <div className="mt-3.5 flex flex-wrap items-baseline gap-x-2 gap-y-1">
          <span className="balance num text-hero leading-none font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
            {balances == null && !balanceError ? (balanceLate ? <Skel className="inline-block h-10 w-40 align-middle" /> : "\u00a0") : balanceText(balances)}
          </span>
          <span className="text-lg font-semibold text-[var(--color-ink-500)]">USDC</span>
          <button
            type="button"
            onClick={onRefresh}
            disabled={refreshing}
            title={t("잔액 새로고침", "Refresh balance")}
            aria-label={t("잔액 새로고침", "Refresh balance")}
            // 도는 동안 흐리게 하지 않고 진하게 — 옅은 회색에 반투명까지 겹치면 돌아가는 게 안 보인다.
            className={cn(
              "ml-1 self-center w-8 h-8 grid place-items-center rounded-full transition-colors disabled:cursor-default",
              spin.spinning
                ? "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)]"
                : "text-[var(--color-ink-300)] hover:text-[var(--color-ink-700)]",
            )}
          >
            <span className={cn("inline-flex", spin.className)} onAnimationIteration={spin.onAnimationIteration}>
              <RotateCw size={14} />
            </span>
          </button>
        </div>
        <p className="mt-4 text-md text-[var(--color-ink-500)] num">
          {balanceError ? (
            <span className="text-[var(--color-danger)]">{t("잔액을 읽지 못했습니다 — ", "Couldn't read the balance — ")}{balanceError}</span>
          ) : spent == null ? (
            t("오늘 쓴 돈을 못 읽었습니다 · 결제는 한도 확인이 막습니다", "Couldn't read today's spending · payments stay blocked by the limit check")
          ) : (
            t(`오늘 총 ${money(spent)} USDC 를 썼습니다`, `Spent ${money(spent)} USDC in total today`)
          )}
        </p>

        {/* 게이지 둘 — 오늘 한도 위, 프로젝트 예산 아래. 한 단으로 쌓고 폭(HOME_W)을 아래 띠와 맞춘다. */}
        <div className={cn("mt-12 grid grid-cols-1 gap-8", HOME_W)}>
          <Gauge
            title={t("오늘 한도", "Today's limit")}
            total={dailyKind === "set" ? money(daily) : dailyKind === "unlimited" ? t("없음", "none") : ""}
            value={
              dailyKind === "loading"
                ? "—"
                : dailyKind === "unknown"
                  ? t("한도 못 읽음 · 결제 막힘", "Limit unreadable · blocked")
                  : dailyKind === "unlimited"
                    ? t("한도 없이 씁니다", "No daily limit")
                    : spent == null
                      ? "—"
                      : t(`${minusDec(daily, spent)} 남음`, `${minusDec(daily, spent)} left`)
            }
            fill={dailyKind === "set" && spent != null ? ratio(minusDec(daily, spent), daily) : 0}
            warn={dailyKind === "unknown"}
            track={dailyKind === "set" && spent != null}
          />
          <Gauge
            title={t("프로젝트 예산", "Project budget")}
            total={job ? money(job.budget) : ""}
            value={
              locked
                ? t("긴급 잠금 중 · 결제 멈춤", "Emergency lock on · payments paused")
                : job
                  ? t(`${money(job.left)} 남음`, `${money(job.left)} left`)
                  : t("진행 중인 프로젝트 없음", "No project in progress")
            }
            fill={job && !locked ? ratio(job.left, job.budget) : 0}
            muted={!job || locked}
          />
        </div>

        {/* 맨 아래 — 띠(잠금·자율 결제·백업·설정 고장, 있을 때만) → 받기·보내기 → 토큰 목록(접기/펼치기).
            게이지·띠·하단 줄이 같은 오른쪽 선(HOME_W)에 맞도록 폭을 하나로 통일한다. */}
        <div className="mt-auto pt-10">
          {notices && <div className={cn("mb-6 flex flex-col gap-3 [&>*]:max-w-none", HOME_W)}>{notices}</div>}
          <div className={cn("flex flex-col gap-6 min-w-0", HOME_W)}>
            <div className="flex items-center gap-2">
              <GhostButton size="lg" onClick={onReceive}>
                <QrCode size={16} />
                {t("받기", "Receive")}
              </GhostButton>
              <GhostButton size="lg" onClick={onSend}>
                <Send size={16} />
                {t("보내기", "Send")}
              </GhostButton>
            </div>
            <TokenListSection
              sol={balances?.sol}
              usdc={balances?.usdc}
              tokens={customTokens}
              balancesByMint={tokenBalances}
              onAdd={onAddToken}
              onRemove={onRemoveToken}
            />
          </div>
        </div>
      </section>

      {panelOpen && (
        <JobPanel
          job={job}
          locked={locked}
          entries={history}
          onEnd={onEndJob}
          ended={endedJob}
          onResume={onResumeJob}
          onOpenJob={onOpenJob}
          className="min-[880px]:h-screen"
        />
      )}
    </div>
  );
}

/** 홈의 게이지·띠·하단 버튼이 함께 쓰는 기준 폭 — 자율 결제 잠김 문장과 버튼이 한 줄에 들어가고 오른쪽 끝이 맞는다. */
const HOME_W = "w-full max-w-[600px]";

function TokenListSection({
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
  return (
    <div className="flex items-center justify-between gap-3 py-2.5">
      <div className="min-w-0 flex items-baseline gap-2">
        <span className={cn("text-md font-semibold", ink)}>{symbol}</span>
        {name && name !== symbol && <span className={cn("text-sm truncate", muted)}>{name}</span>}
      </div>
      <div className="shrink-0 flex items-center gap-2">
        <span className={cn("num text-md", ink)}>{amount != null ? fmtExact(amount) : "—"}</span>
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
