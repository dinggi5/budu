// 설정 줄 — 표시 통화(끄기 · KRW · USD). 언어 줄과 짝을 이루고, 고르면 «저장하기» 와 무관하게 바로 적용된다.

import { useRef, useState } from "react";
import { chooseDisplayCurrency, useDisplayCurrency, type Currency } from "@/lib/fiat";
import { t } from "@/lib/i18n";
import { Segmented } from "./Rows";

export function CurrencyRow() {
  const current = useDisplayCurrency();
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const busyRef = useRef(false);

  // 이미 켜진 쪽을 눌러도 저장한다 — 고른 적이 없어 언어를 따라가던 값을 그 통화로 굳힌다.
  async function pick(next: Currency) {
    if (current === null || busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setFailed(false);
    try {
      await chooseDisplayCurrency(next);
    } catch {
      setFailed(true);
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <div className="min-w-0 pr-3">
        <p className="text-md">{t("표시 통화", "Display currency")}</p>
        <p
          className={
            failed
              ? "mt-0.5 text-sm leading-snug text-[var(--color-danger)]"
              : "mt-0.5 text-sm leading-snug text-[var(--color-ink-500)]"
          }
        >
          {failed
            ? t("표시 통화를 저장하지 못했습니다. 그대로 뒀습니다.", "Couldn't save the display currency, so nothing changed.")
            : t(
                "메인넷 잔액 옆에 어림 금액을 표시합니다. 끄면 시세를 요청하지 않습니다. 시세 제공: CoinGecko",
                "Shows an estimate next to mainnet balances. Off stops price requests. Prices by CoinGecko.",
              )}
        </p>
      </div>
      <Segmented
        options={[
          { value: "OFF", label: t("끄기", "Off") },
          { value: "KRW", label: "₩ KRW" },
          { value: "USD", label: "$ USD" },
        ]}
        value={current}
        onPick={(v) => void pick(v as Currency)}
        disabled={busy || current === null}
      />
    </div>
  );
}
