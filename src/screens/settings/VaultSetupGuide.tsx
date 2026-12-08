// 설정 «회사 금고» 연결 안내 카드 — 3계층 역할 분리와 Squads Spending Limits 세팅 흐름.

import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Copy, ExternalLink } from "lucide-react";
import { shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";

export function VaultSetupGuide({ address }: { address: string }) {
  const [copied, copy, copiedText] = useCopy();

  return (
    <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-4 py-3.5 space-y-2.5 text-sm">
      <div className="flex items-center justify-between gap-2">
        <p className="font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
          {t("Squads 회사 금고 연결 흐름", "How Squads company vault works")}
        </p>
        <button
          type="button"
          onClick={() => void openUrl("https://app.squads.so")}
          className="inline-flex items-center gap-1 text-sm font-semibold text-[var(--color-ok)] hover:underline shrink-0"
        >
          {t("Squads 앱 열기", "Open Squads")}
          <ExternalLink size={12} />
        </button>
      </div>

      <ul className="space-y-1 text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] leading-relaxed">
        <li>
          <b className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
            {t("1. 관리자 지갑", "1. Admin signer wallet")}
          </b>{" "}
          — {t("Tangem·Ledger·Phantom 등 기존 지갑이 금고 생성·변경을 승인합니다.", "Existing wallets (Tangem, Ledger, Phantom) approve vault setup and policy changes.")}
        </li>
        <li>
          <b className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
            {t("2. Squads 회사 금고", "2. Squads Vault")}
          </b>{" "}
          — {t("회사 본체 USDC를 다중 서명으로 격리 보관합니다.", "Holds main company USDC behind multisig protection.")}
        </li>
        <li>
          <b className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
            {t("3. 부두 운영 지갑", "3. Budu operating wallet")}
          </b>{" "}
          — {t("실사용 금고에서는 지출 한도만 부여해 한도 안에서만 USDC를 충전해 씁니다.", "For production vaults, grant only a periodic spending limit to top up USDC for AI payments.")}
        </li>
      </ul>

      <ol className="list-decimal list-inside space-y-1 text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] leading-relaxed pt-0.5">
        <li>
          {t(
            "app.squads.so에서 회사 멀티시그 금고를 만들고 금고 입금 주소(Vault)에 USDC를 입금합니다.",
            "Create a multisig vault on app.squads.so and deposit USDC into its Vault address.",
          )}
        </li>
        <li>
          {t(
            "Squads의 Spending Limits에서 USDC 한도를 만들고 Member·수취 주소에 아래 부두 지갑 주소를 등록합니다.",
            "In Squads Spending Limits, add a USDC limit with this Budu wallet address as Member and Destination.",
          )}
        </li>
        <li>
          {t(
            "Squads 멀티시그 주소(Multisig PDA)를 아래에 붙여 넣고 «한도 찾기» → «금고 연결»을 누릅니다.",
            "Paste the Squads Multisig PDA below and click Find limits → Connect vault.",
          )}
        </li>
      </ol>

      <p className="text-sm text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] leading-relaxed">
        {t(
          "참고: app.squads.so 웹 앱의 Spending Limits 메뉴는 Squads 유료 플랜 기능입니다. 온체인 프로그램 자체는 개방돼 있어 데브넷에서는 아래 «데브넷 테스트 금고 만들기»로 무료 체험할 수 있습니다.",
          "Note: the Spending Limits UI on app.squads.so requires a paid Squads plan. On Devnet, you can test the same on-chain program for free using Create a Devnet test vault below.",
        )}
      </p>

      {address && (
        <div className="pt-1 flex items-center justify-between gap-2">
          <span className="text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">{t("내 부두 지갑 주소", "This Budu wallet address")}</span>
          <button
            type="button"
            onClick={() => void copy(address)}
            className="inline-flex items-center gap-1.5 font-mono text-sm text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] hover:underline"
          >
            <span>{shortenAddress(address)}</span>
            {copied && copiedText === address ? (
              <Check size={12} className="text-[var(--color-ok)]" />
            ) : (
              <Copy size={12} />
            )}
          </button>
        </div>
      )}
    </div>
  );
}
