// 받기 카드 — 주소 QR + 복사 + (테스트넷) 테스트 코인 Faucet / (메인넷) 거래소 입금 안내 + (브릿지가 있는 체인) 공식 브릿지 한 줄.

import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { motion } from "framer-motion";
import { Check, Copy, Droplets, Fuel } from "lucide-react";
import { QRCodeSVG } from "qrcode.react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { notifySync } from "@/lib/sync";
import { useCopy } from "@/lib/useCopy";
import { cardBase, enter, primaryBtn, secondaryBtn, CloseButton, FaucetButton } from "@/components/ui";
import { t } from "@/lib/i18n";

export function ReceiveCard({ address, onClose }: { address: string; onClose: () => void }) {
  const chain = useChain();
  const [copied, copy, copiedText] = useCopy();
  const [copyWarn, setCopyWarn] = useState(false);
  const [demoTopped, setDemoTopped] = useState(false);
  const isDemo = Boolean(import.meta.env.BUDU_BROWSER_DEMO);

  async function openFaucet(url: string) {
    const ok = await copy(address);
    setCopyWarn(!ok);
    try {
      await openUrl(url);
    } catch {
      /* opener 실패는 조용히 무시 */
    }
  }

  async function demoFaucet() {
    try {
      await invoke("demo_faucet", { address });
      notifySync();
      setDemoTopped(true);
    } catch {
      /* 무시 */
    }
  }

  if (isDemo) {
    return (
      <motion.section {...enter} className={cn(cardBase, "relative px-6 py-8")}>
        <CloseButton onClose={onClose} />
        <p className="text-sm text-[var(--color-ink-500)]">{t("체험 전용 모의 주소", "Demo-only mock address")}</p>
        <p className="mt-5 text-sm font-mono tracking-tight text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] break-all leading-relaxed text-center">
          {address}
        </p>
        <p className="mt-4 rounded-[10px] bg-[var(--color-danger)]/10 px-3.5 py-2.5 text-sm leading-relaxed text-[var(--color-danger)]">
          {t(
            "웹 체험하기용 모의 주소이며 서명 키가 없습니다. 거래소나 외부 지갑에서 실제 USDC·SOL을 보내지 마십시오.",
            "This is a mock address for the browser demo with no signing key. Never send real USDC or SOL here.",
          )}
        </p>
        <button type="button" onClick={() => void demoFaucet()} className={cn(primaryBtn, "mt-5 h-10 w-full")}>
          {demoTopped ? (
            <>
              <Check size={14} />
              {t("모의 +10 USDC 충전됨", "Added +10 mock USDC")}
            </>
          ) : (
            <>
              <Droplets size={14} />
              {t("모의 +10 USDC 충전", "Add +10 mock USDC")}
            </>
          )}
        </button>
      </motion.section>
    );
  }

  return (
    <motion.section {...enter} className={cn(cardBase, "relative px-6 py-8")}>
      <CloseButton onClose={onClose} />

      <p className="text-sm text-[var(--color-ink-500)]">{t("받는 주소", "Receiving address")}</p>

      <div className="mt-6 flex justify-center">
        <div className="p-4 rounded-[10px] bg-white dark:bg-[var(--color-night-ink)] border border-[var(--color-ivory-300)] dark:border-transparent">
          <QRCodeSVG value={address} size={176} bgColor="transparent" fgColor="#1A1A19" level="M" />
        </div>
      </div>

      <p className="mt-6 text-sm font-mono tracking-tight text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] break-all leading-relaxed text-center select-all">
        {address}
      </p>

      <button
        type="button"
        onClick={() =>
          void copy(address).then((ok) => {
            setCopyWarn(!ok);
          })
        }
        className={cn(secondaryBtn, "mt-4 w-full")}
      >
        {copied && copiedText === address ? (
          <>
            <Check size={13} className="text-[var(--color-ok)]" />
            {t("복사됨", "Copied")}
          </>
        ) : (
          <>
            <Copy size={13} />
            {t("주소 복사", "Copy address")}
          </>
        )}
      </button>
      {copyWarn && (
        <p className="mt-2 text-center text-sm text-[var(--color-danger)]">
          {t("클립보드 복사에 실패했습니다. 위 주소를 직접 복사해 주십시오.", "Couldn't copy to clipboard. Copy the address above manually.")}
        </p>
      )}

      {chain.testnet ? (
        <div className="mt-6 pt-5 border-t border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]">
          <p className="text-sm text-[var(--color-ink-500)]">{t("테스트 코인 받기", "Get test coins")}</p>
          <p className="mt-1.5 text-sm leading-relaxed text-[var(--color-ink-300)]">
            {t(
              // 조사를 체인 이름 뒤에 붙이지 않는다 — 이름이 바뀌면 받침이 갈려 고정 조사가 틀린다.
              // 이름을 문장 끝으로 빼서 조사를 아예 안 타게 했다.
              `주소가 복사됩니다. 열리는 페이지에 붙여넣고 네트워크를 고르십시오 — ${chain.name}.`,
              `Your address is copied. Paste it on the page that opens and pick ${chain.name}.`,
            )}
          </p>
          {/* 결제엔 USDC 만 필요하다(x402 수수료는 페이실리테이터). SOL 은 데모 판매자 계정 등 따로 쓸 때만. */}
          <div className={cn("mt-3 grid gap-2", chain.solFaucet ? "grid-cols-2" : "grid-cols-1")}>
            {chain.usdcFaucet && (
              <FaucetButton icon={<Droplets size={13} />} label="USDC" sub="Circle" onClick={() => openFaucet(chain.usdcFaucet!)} />
            )}
            {chain.solFaucet && (
              <FaucetButton icon={<Fuel size={13} />} label="SOL" sub="Solana" onClick={() => openFaucet(chain.solFaucet!)} />
            )}
          </div>
        </div>
      ) : (
        <div className="mt-6 pt-5 border-t border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]">
          <p className="text-sm text-[var(--color-ink-500)]">{t("USDC 충전", "Adding USDC")}</p>
          <p className="mt-1.5 text-sm leading-relaxed text-[var(--color-ink-300)]">
            {t(
              <>
                거래소나 다른 지갑에서 보낼 때는 반드시 <b>솔라나</b> 네트워크를 고르십시오.
              </>,
              <>
                When sending from an exchange or another wallet, always pick the <b>{chain.depositNetwork ?? chain.name}</b> network.
              </>,
            )}
          </p>
        </div>
      )}
    </motion.section>
  );
}
