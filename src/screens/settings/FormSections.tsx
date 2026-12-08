import { ChevronDown, CreditCard, Network, Power, ShieldCheck } from "lucide-react";
import { cn } from "@/lib/cn";
import { CHAINS, useChain, type ChainConfig } from "@/lib/chain";
import { usePrivacy } from "@/lib/privacy";
import { useHideZeroTokens } from "@/lib/tokens";
import { useHelp } from "@/components/HelpTip";
import type { Account, NetLimits, Settings } from "@/lib/types";
import type { Contacts } from "@/lib/useContacts";
import { inputBase } from "@/components/ui";
import { t } from "@/lib/i18n";
import { isWindows } from "@/lib/platform";
import {
  Section,
  ContactBook,
  RowGroup,
  ToggleRow,
  LockRow,
  LanguageRow,
  ThemeRow,
  PriorityFeeRow,
  UnitInput,
  LimitGroup,
} from "@/screens/settings/parts";
import { NotifySection } from "./NotifySection";
import { PasswordChangeRow } from "./PasswordChangeRow";
import { CurrencyRow } from "./CurrencyRow";

export const RPC_CUSTOM = "__custom__";

// Settings 의 boolean 필드만 — toggle() 이 실수로 문자열/숫자 필드를 뒤집지 못하게 좁힌다.
export type BoolSettingKey =
  | "lock_on_blur"
  | "notify_auto"
  | "notify_approval"
  | "notify_limit"
  | "notify_hide_amount"
  | "auto_trusted_only"
  | "auto_learn_trusted";

// 한도 셋 — 체인별(`limits`)이 정본이고 평평한 세 칸은 백엔드가 활성 체인 값으로 채우는 보기 칸이라 보내지 않는다.
export const LIMIT_KEYS = ["single_usdc", "daily_usdc", "auto_approve_usdc"] as const;
export type LimitKey = (typeof LIMIT_KEYS)[number];

// RPC 프리셋은 활성 체인에 따라 달라진다(공식·PublicNode URL이 체인별로 다름).
// ①공식 ②로그 안 남긴다 표방하는 대체 공개 RPC ③직접 입력(본인 키/노드 = 진짜 프라이버시).
// "공식"의 url 은 빈 값 = "활성 체인의 공식 RPC를 따라간다"(백엔드 effective_rpc 가 해석). 구체 URL 을
// 저장하면 체인을 바꿔도 옛 RPC 에 고정되는 함정이 생긴다.
export function rpcPresets(chain: ChainConfig): { label: string; url: string }[] {
  const presets = [{ label: t(`${chain.name} 공식`, `${chain.name} official`), url: "" }];
  // PublicNode 가 없는 클러스터(지금은 데브넷)는 이 줄 자체를 안 만든다 — 없는 대체 RPC 를 있는 척 채우면
  // "로그 안 남김"이라는 프라이버시 약속이 거짓이 된다. 그 체인은 공식 / 직접 입력 둘뿐.
  if (chain.publicNode) {
    presets.push({ label: t("PublicNode (로그 없음 표방)", "PublicNode (claims no logs)"), url: chain.publicNode });
  }
  return presets;
}

// 저장된 rpc_url 을 프리셋 표현으로 정규화. 옛 설정이 구체 공식 URL 을 박아 뒀어도 "공식"(빈 값)으로
// 인식되게 해, 드롭다운이 "직접 입력"으로 잘못 보이지 않게 한다.
export function presetUrl(rpc: string | undefined, chain: ChainConfig): string {
  return !rpc || rpc === chain.defaultRpc ? "" : rpc;
}

export function SettingsFormSections({
  s,
  accounts,
  lim,
  chain,
  presets,
  autopayOff,
  rpcCustom,
  setRpcCustom,
  dirty,
  savedChain,
  book,
  autostart,
  autostartError,
  toggleAutostart,
  menubar,
  menubarError,
  toggleMenubar,
  field,
  limitField,
  toggle,
  toggleMutedAccount,
  toggleMutedAgent,
  selectChain,
}: {
  s: Settings;
  accounts: Account[];
  lim: NetLimits;
  chain: ChainConfig;
  presets: { label: string; url: string }[];
  autopayOff: boolean;
  rpcCustom: boolean;
  setRpcCustom: (v: boolean) => void;
  dirty: boolean;
  savedChain: number | undefined;
  book: Contacts;
  autostart: boolean | null;
  autostartError: boolean;
  toggleAutostart: () => void;
  menubar: boolean | null;
  menubarError: boolean;
  toggleMenubar: () => void;
  field: (key: keyof Settings, value: string) => void;
  limitField: (key: LimitKey, value: string) => void;
  toggle: (key: BoolSettingKey) => void;
  toggleMutedAccount: (index: number) => void;
  toggleMutedAgent: (id: string) => void;
  selectChain: (id: number) => void;
}) {
  const activeChain = useChain();
  const { hideBalances, toggleHideBalances } = usePrivacy();
  const [hideZeroTokens, toggleHideZeroTokens] = useHideZeroTokens();
  const { showTips, toggleShowTips } = useHelp();
  return (
    <>
      {/* 앱 — 상시 구동: 창을 닫아도 백그라운드에서 결제 요청을 받는다 */}
      <Section
        icon={<Power size={13} className="text-[var(--color-ok)]" />}
        title={t("앱", "App")}
        delay={0.16}
      >
        <RowGroup first>
          <ToggleRow
            title={t("로그인 시 자동 시작", "Start at login")}
            desc={autostartError ? t("현재 상태를 확인하거나 저장하지 못했습니다.", "Couldn't read or save this setting.") : undefined}
            checked={autostart ?? false}
            onToggle={toggleAutostart}
          />
          <ToggleRow
            title={
              isWindows
                ? t("시스템 트레이에 두기", "Show in system tray")
                : t("메뉴바에 두기", "Show in menu bar")
            }
            desc={menubarError ? t("현재 상태를 확인하거나 저장하지 못했습니다.", "Couldn't read or save this setting.") : undefined}
            checked={menubar ?? true}
            onToggle={toggleMenubar}
          />
          <ToggleRow
            title={t("간편 도움말 표시", "Show quick help tips")}
            desc={t("화면의 도움말 버튼으로 설명 가이드를 볼 수 있습니다.", "Use the help buttons on screen to view short guides.")}
            checked={showTips}
            onToggle={toggleShowTips}
          />
          <ToggleRow
            title={t("잔액 0 토큰 숨기기", "Hide zero-balance tokens")}
            desc={t("홈 토큰 목록에서 잔액이 0인 추가 토큰을 숨깁니다.", "Hides added tokens with a zero balance on Home.")}
            checked={hideZeroTokens}
            onToggle={toggleHideZeroTokens}
          />
          <ThemeRow />
          <LanguageRow dirty={dirty} />
          {!activeChain.testnet && <CurrencyRow />}
        </RowGroup>
      </Section>

      {/* 네트워크 — 데브넷 ↔ 메인넷 런타임 전환.
          메인넷 선택 시엔 실돈 경고를 콜아웃으로 올려 위계를 준다. */}
      <Section
        icon={<Network size={13} className="text-[var(--color-ok)]" />}
        title={t("네트워크", "Network")}
        delay={0.08}
      >
        <div className="grid grid-cols-2 gap-2">
          {CHAINS.map((c) => {
            const active = c.id === s.chain_id;
            const isMainnet = !c.testnet;
            return (
              <button
                key={c.id}
                type="button"
                aria-pressed={active}
                onClick={() => selectChain(c.id)}
                className={cn(
                  "rounded-[var(--radius-card)] border px-2 py-3 text-sm transition-colors",
                  active
                    ? isMainnet
                      ? "border-[var(--color-ok)] bg-[var(--color-ok)]/10 text-[var(--color-ok)] font-semibold"
                      : "border-[var(--color-ink-500)] bg-[var(--color-ivory-200)]/80 dark:bg-[var(--color-night-700)] text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] font-semibold"
                    : "border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)] text-[var(--color-ink-500)] hover:border-[var(--color-ink-300)]",
                )}
              >
                <span className="inline-flex items-center justify-center gap-1.5">
                  <span
                    aria-hidden
                    className={cn(
                      "w-1.5 h-1.5 shrink-0 rounded-full",
                      isMainnet ? "bg-[var(--color-ok)]" : "bg-[var(--color-ink-300)]",
                    )}
                  />
                  <span>{c.name}</span>
                </span>
                <span
                  className={cn(
                    "block mt-0.5 text-sm font-normal",
                    active && isMainnet ? "text-[var(--color-ok)]/80" : "text-[var(--color-ink-500)]",
                  )}
                >
                  {c.testnet ? t("테스트용", "Testnet") : t("실제 자금", "Real funds")}
                </span>
              </button>
            );
          })}
        </div>
        {!chain.testnet && (
          <p className="mt-2.5 text-sm text-[var(--color-danger)]">
            {t("메인넷은 실제 자금이 오갑니다.", "Mainnet moves real funds.")}
          </p>
        )}
        <RowGroup>
          <PriorityFeeRow value={s.priority_fee} onChange={(v) => field("priority_fee", v)} />
        </RowGroup>
      </Section>

      {/* 결제: 한도·자율 결제·거래처 주소록(화이트리스트) / 보안: 잠금·알림 금액·RPC 서버.
          앱 밖에서 바뀐 설정을 막는 «설정 보호» 는 안 보이는 장치라 여기 칸이 없다(바뀌었을 때만 팝업 — SealDialogs). */}
      <Section
        icon={<CreditCard size={13} className="text-[var(--color-ok)]" />}
        title={t("결제", "Payments")}
        delay={0}
      >
        <p className="text-md leading-relaxed text-[var(--color-ink-500)]">
          {t(
            "한도를 넘으면 결제를 막아줍니다. (0으로 두면 한도 무제한)",
            "Payments over a limit are blocked. (0 means no limit.)",
          )}
        </p>

        <div className="mt-5">
          <LimitGroup
            token="USDC"
            single={lim.single_usdc}
            daily={lim.daily_usdc}
            onSingle={(v) => limitField("single_usdc", v)}
            onDaily={(v) => limitField("daily_usdc", v)}
          />
        </div>

        <p className="mt-6 text-md leading-relaxed text-[var(--color-ink-500)]">
          {t(
            "설정 금액 이하의 결제를 자동으로 승인합니다. (0으로 두면 상시 비밀번호)",
            "Payments up to the amount you set are approved automatically. (0 means always ask for the password.)",
          )}
        </p>

        <div className="mt-5 max-w-[calc(50%-6px)]">
          <UnitInput
            label={t("자율 결제 금액", "Autopay amount")}
            unit="USDC"
            value={lim.auto_approve_usdc}
            onChange={(v) => limitField("auto_approve_usdc", v)}
          />
        </div>

        {/* 화이트리스트(주소록에서 자동 승인을 켠 주소)는 자율 결제에만 의미가 있다 — 금액이 0(꺼짐)이면 흐리게. 미리 맞춰 둘 수는 있다. */}
        <div className={cn("transition-opacity duration-[var(--duration-base)]", autopayOff && "opacity-40")}>
          <RowGroup>
            <ToggleRow
              title={t("화이트리스트 자율 결제", "Whitelist autopay")}
              desc={t(
                "주소록에서 자동 승인을 켠 주소(화이트리스트)에만 자율 결제를 허용합니다.",
                "Autopay only goes to addresses with auto-approve on in your address book (your whitelist).",
              )}
              checked={s.auto_trusted_only}
              onToggle={() => toggle("auto_trusted_only")}
            />
          </RowGroup>
        </div>

        <ContactBook
          book={book}
          chainId={savedChain}
          trustedOnly={s.auto_trusted_only || autopayOff}
          autoLearn={s.auto_learn_trusted ?? false}
          onToggleAutoLearn={() => toggle("auto_learn_trusted")}
          locked={s.chain_id !== savedChain}
        />
      </Section>

      <NotifySection
        s={s}
        accounts={accounts}
        onToggle={toggle}
        onToggleMutedAccount={toggleMutedAccount}
        onToggleMutedAgent={toggleMutedAgent}
      />

      <Section
        icon={<ShieldCheck size={13} className="text-[var(--color-ok)]" />}
        title={t("보안", "Security")}
        delay={0.04}
      >
        {/* 프라이버시 모드 — 홈 눈 아이콘과 즉시 연동. 자율 결제 여부와 무관하게 항상 활성화. */}
        <RowGroup first>
          <ToggleRow
            title={t("잔액 · 금액 가리기", "Hide balances & amounts")}
            desc={t(
              "홈 잔액과 결제 내역 금액을 가립니다.",
              "Hides home balances and payment amounts.",
            )}
            checked={hideBalances}
            onToggle={toggleHideBalances}
          />
        </RowGroup>

        {/* 잠금은 자율 결제 세션에만 의미가 있다 — 자율이 꺼져 있으면 흐리게. */}
        <div className={cn("transition-opacity duration-[var(--duration-base)]", autopayOff && "opacity-40")}>
          <RowGroup>
            <LockRow value={s.auto_lock_mins} onChange={(v) => field("auto_lock_mins", v)} />
            <ToggleRow
              title={t("자리 비우면 자동 잠금", "Lock when you step away")}
              desc={t(
                "다른 앱으로 전환하거나 화면이 전환되면 세션을 즉시 잠가 보호합니다.",
                "Switching to another app or another screen locks the session at once.",
              )}
              checked={s.lock_on_blur}
              onToggle={() => toggle("lock_on_blur")}
            />
          </RowGroup>
        </div>

        <PasswordChangeRow />

        {/* RPC 서버 — 프라이버시: 공개 RPC는 내 IP↔지갑을 볼 수 있음 */}
        <p className="mt-6 text-md text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">{t("RPC 서버", "RPC server")}</p>
        <div className="mt-1.5">
          <p className="text-md leading-relaxed text-[var(--color-ink-500)]">
            {t(
              "메인넷을 쓰거나 프라이버시가 중요하면 개인 전용(프라이빗) RPC 주소(Helius·QuickNode 등)를 입력해 주세요.",
              "On mainnet or if privacy matters, enter a private RPC URL (such as Helius or QuickNode).",
            )}
          </p>
          <div className="relative mt-4">
            <select
              value={rpcCustom ? RPC_CUSTOM : presetUrl(s.rpc_url, chain)}
              aria-label={t("RPC 엔드포인트", "RPC endpoint")}
              onChange={(e) => {
                const v = e.target.value;
                if (v === RPC_CUSTOM) {
                  setRpcCustom(true);
                } else {
                  setRpcCustom(false);
                  field("rpc_url", v);
                }
              }}
              className={cn(inputBase, "appearance-none pr-10 text-md cursor-pointer")}
            >
              {presets.map((p) => (
                <option key={p.label} value={p.url}>
                  {p.label}
                </option>
              ))}
              <option value={RPC_CUSTOM}>{t("직접 입력…", "Enter your own…")}</option>
            </select>
            <ChevronDown size={15} aria-hidden className="pointer-events-none absolute right-3.5 top-1/2 -translate-y-1/2 text-[var(--color-ink-500)] dark:text-[var(--color-night-ink-soft)]" />
          </div>
          {rpcCustom && (
            <input
              value={s.rpc_url}
              onChange={(e) => field("rpc_url", e.target.value)}
              placeholder="https://…"
              spellCheck={false}
              autoCapitalize="off"
              className={cn(inputBase, "mt-2 text-sm")}
            />
          )}
        </div>
      </Section>
    </>
  );
}
