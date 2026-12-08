// 큰 창의 홈 — «장부». 모든 페이지가 이 화면을 기준으로 맞춘다.
//
// 모양: 왼쪽 64px 아이콘 레일 / 가운데 잔액 숫자 하나(64px) + 게이지 둘(오늘 한도·작업 예산) + 맨 아래 받는 주소 /
// 오른쪽 320px 회색 판 = 작업 패널(열린 작업 + 일지, ledger/JobPanel — 홈에만 있다).
// 카드·테두리를 빼고 숫자와 여백으로 위계를 세운다. 보라는 돈이 걸린 곳(게이지 채움·작업 아이콘)에만.
//
// 데이터는 WalletScreen 이 이미 폴링하는 것을 그대로 받는다. 금액·상태 규칙은 lib/ledger.ts 한 곳.

import { ChevronDown, Eye, EyeOff, Landmark, PanelRight, QrCode, RotateCw, Send } from "lucide-react";
import { cn } from "@/lib/cn";
import { isCustomRpc, useChain } from "@/lib/chain";
import { accountName } from "@/lib/format";
import { t } from "@/lib/i18n";
import { balanceText, limitKind, minusDec, money, ratio } from "@/lib/ledger";
import { MASK, usePrivacy } from "@/lib/privacy";
import { JobPanel } from "@/screens/ledger/JobPanel";
import { useSmoothSpin } from "@/components/ui";
import { Gauge, GhostButton, IconButton, Skel, useDelayed } from "@/components/win";
import { FiatNote } from "@/components/FiatNote";
import type { Account, AgentStatus, Balances, CustomToken, HistoryEntry, JobView, Settings, SpendView } from "@/lib/types";
import { TokenListSection } from "./home/TokenListSection";
import { NetworkDropdown } from "./home/NetworkDropdown";

export { Rail, type RailPage } from "./home/Rail";

/** 홈의 게이지·띠·하단 버튼이 함께 쓰는 기준 폭 — 자율 결제 잠김 문장과 버튼이 한 줄에 들어가고 오른쪽 끝이 맞는다. */
const HOME_W = "w-full max-w-[600px]";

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
  onSwitchChain,
  settings,
  settingsBroken = false,
  spend,
  job,
  onEndJob,
  endedJob,
  onResumeJob,
  history,
  onOpenJob,
  onReceive,
  onSend,
  hasVault,
  onVaultTopup,
  customTokens,
  tokenBalances,
  onAddToken,
  onRemoveToken,
  onReclaimBusyChange,
  suspended = false,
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
  /** 설정의 «네트워크» 묶음으로 이동. */
  onNetwork: () => void;
  /** 홈 드롭다운에서 네트워크를 바로 전환한다. */
  onSwitchChain: (chainId: number) => Promise<void>;
  settings: Settings | null;
  settingsBroken?: boolean;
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
  hasVault?: boolean;
  onVaultTopup?: () => void;
  /** 사용자가 추가한 토큰 목록(디스크 저장분 — 잔액 조회 실패 시에도 표시). */
  customTokens: CustomToken[];
  /** 추가 토큰의 민트별 잔액 문자열(미조회·실패 시 undefined → "—"). */
  tokenBalances: Record<string, string>;
  onAddToken: () => void;
  onRemoveToken: (mint: string, expectedChainId: number) => void;
  /** 빈 토큰 계정을 닫는 서명이 나가는 동안 true. */
  onReclaimBusyChange?: (busy: boolean) => void;
  /** 결제 승인 등 최상위 모달이 열려 있으면 홈 내부 확인창의 Escape·포커스 트랩을 양보한다. */
  suspended?: boolean;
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
  const { hideBalances, toggleHideBalances } = usePrivacy();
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
      <section className="min-w-0 flex flex-col px-8 min-[880px]:px-14 pt-[72px] win-native:pt-8 pb-10 min-[880px]:overflow-y-auto">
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
          <NetworkDropdown
            disabled={settings === null}
            settingsBroken={settingsBroken}
            customRpc={isCustomRpc(settings?.rpc_url, chain)}
            suspended={suspended}
            onSwitch={onSwitchChain}
            onOpenSettings={onNetwork}
          />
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
            {hideBalances
              ? MASK
              : balances == null && !balanceError
                ? balanceLate
                  ? <Skel className="inline-block h-10 w-40 align-middle" />
                  : "\u00a0"
                : balanceText(balances)}
          </span>
          <span className="text-lg font-semibold text-[var(--color-ink-500)]">USDC</span>
          <button
            type="button"
            onClick={toggleHideBalances}
            title={hideBalances ? t("잔액 보이기", "Show balances") : t("잔액 가리기", "Hide balances")}
            aria-label={hideBalances ? t("잔액 보이기", "Show balances") : t("잔액 가리기", "Hide balances")}
            aria-pressed={hideBalances}
            className="ml-1 self-center w-8 h-8 grid place-items-center rounded-full transition-colors text-[var(--color-ink-300)] hover:text-[var(--color-ink-700)] dark:hover:text-[var(--color-night-ink)]"
          >
            {hideBalances ? <EyeOff size={15} /> : <Eye size={15} />}
          </button>
          <button
            type="button"
            onClick={onRefresh}
            disabled={refreshing}
            title={t("잔액 새로고침", "Refresh balance")}
            aria-label={t("잔액 새로고침", "Refresh balance")}
            // 도는 동안 흐리게 하지 않고 진하게 — 옅은 회색에 반투명까지 겹치면 돌아가는 게 안 보인다.
            className={cn(
              "self-center w-8 h-8 grid place-items-center rounded-full transition-colors disabled:cursor-default",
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
        {/* 표시 통화 어림값 — 메인넷에서 켜져 있을 때만 한 줄. 시세 로딩·확인 불가 상태도 같은 자리에 안내한다. */}
        <FiatNote symbol="USDC" amount={balanceError ? undefined : balances?.usdc} reserve showStatus className="mt-2 text-lg" />
        <p className="mt-4 text-md text-[var(--color-ink-500)] num">
          {balanceError ? (
            <span className="text-[var(--color-danger)]">{t("잔액을 읽지 못했습니다 — ", "Couldn't read the balance — ")}{balanceError}</span>
          ) : spent == null ? (
            t("오늘 쓴 돈을 못 읽었습니다 · 결제는 한도 확인이 막습니다", "Couldn't read today's spending · payments stay blocked by the limit check")
          ) : (
            t(
              `오늘 총 ${hideBalances ? MASK : money(spent)} USDC 를 썼습니다`,
              `Spent ${hideBalances ? MASK : money(spent)} USDC in total today`,
            )
          )}
        </p>

        {/* 게이지 둘 — 오늘 한도 위, 프로젝트 예산 아래. 한 단으로 쌓고 폭(HOME_W)을 아래 띠와 맞춘다. */}
        <div className={cn("mt-12 grid grid-cols-1 gap-8", HOME_W)}>
          <Gauge
            title={t("오늘 한도", "Today's limit")}
            total={dailyKind === "set" ? (hideBalances ? MASK : money(daily)) : dailyKind === "unlimited" ? t("없음", "none") : ""}
            value={
              dailyKind === "loading"
                ? "—"
                : dailyKind === "unknown"
                  ? t("한도 못 읽음 · 결제 막힘", "Limit unreadable · blocked")
                  : dailyKind === "unlimited"
                    ? t("한도 없이 씁니다", "No daily limit")
                    : spent == null
                      ? "—"
                      : t(`${hideBalances ? MASK : minusDec(daily, spent)} 남음`, `${hideBalances ? MASK : minusDec(daily, spent)} left`)
            }
            fill={!hideBalances && dailyKind === "set" && spent != null ? ratio(minusDec(daily, spent), daily) : 0}
            warn={dailyKind === "unknown"}
            track={!hideBalances && dailyKind === "set" && spent != null}
          />
          <Gauge
            title={t("프로젝트 예산", "Project budget")}
            total={job ? (hideBalances ? MASK : money(job.budget)) : ""}
            value={
              locked
                ? t("긴급 잠금 중 · 결제 멈춤", "Emergency lock on · payments paused")
                : job
                  ? t(`${hideBalances ? MASK : money(job.left)} 남음`, `${hideBalances ? MASK : money(job.left)} left`)
                  : t("진행 중인 프로젝트 없음", "No project in progress")
            }
            fill={!hideBalances && job && !locked ? ratio(job.left, job.budget) : 0}
            muted={!job || locked}
            track={!hideBalances && !!job && !locked}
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
              {hasVault && onVaultTopup && (
                <GhostButton size="lg" onClick={onVaultTopup}>
                  <Landmark size={16} />
                  {t("금고 충전", "Vault top-up")}
                </GhostButton>
              )}
            </div>
            <TokenListSection
              address={account.address}
              sol={balances?.sol}
              usdc={balances?.usdc}
              tokens={customTokens}
              balancesByMint={tokenBalances}
              suspended={suspended}
              onAdd={onAddToken}
              onRemove={onRemoveToken}
              onReclaimed={onRefresh}
              onReclaimBusyChange={onReclaimBusyChange}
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
