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

  // 현재 선택한 표시 통화를 즉시 저장한다.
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
            : import.meta.env.BUDU_BROWSER_DEMO
              ? t(
                  "잔액 옆에 통화 금액을 표시합니다. (체험용 고정 환율)",
                  "Shows currency amounts next to balances. (Demo fixed rate)",
                )
              : t(
                  "잔액 옆에 통화 금액을 표시합니다. 시세 제공: CoinGecko",
                  "Shows currency amounts next to balances. Prices by CoinGecko.",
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
