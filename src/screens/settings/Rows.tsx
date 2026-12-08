// 설정 줄 — 자동 잠금·화면 모드·언어·우선순위 수수료·단위 입력·한도 묶음.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronDown } from "lucide-react";
import { cn } from "@/lib/cn";
import { inputBase } from "@/components/ui";
import { HelpTip } from "@/components/HelpTip";
import { chooseLang, lang, t, type Lang } from "@/lib/i18n";

/** 자동 잠금 — 목록에서 고른다. 목록 밖의 옛 값(1~9분)은 그 값을 한 칸 더 보여 준다. */
const LOCK_CHOICES: { mins: string; ko: string; en: string }[] = [
  { mins: "10", ko: "10분", en: "10 min" },
  { mins: "30", ko: "30분", en: "30 min" },
  { mins: "60", ko: "1시간", en: "1 hour" },
  { mins: "240", ko: "4시간", en: "4 hours" },
  { mins: "1440", ko: "1일", en: "1 day" },
  { mins: "10080", ko: "7일", en: "7 days" },
  { mins: "0", ko: "잠그지 않음", en: "Never" },
];

export function LockRow({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const v = value.trim();
  const known = LOCK_CHOICES.some((c) => c.mins === v);
  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <div className="min-w-0 pr-3">
        <p className="text-md">{t("자동 잠금", "Auto-lock")}</p>
        <p className="mt-0.5 text-sm leading-snug text-[var(--color-ink-500)]">
          {t(
            "마지막 결제 후 자율 결제를 자동으로 잠급니다.",
            "Automatically locks autopay after your last payment.",
          )}
        </p>
      </div>
      <div className="relative inline-flex items-center">
        <select
          value={v}
          onChange={(e) => onChange(e.target.value)}
          aria-label={t("자동 잠금", "Auto-lock")}
          className={cn(
            "appearance-none h-9 rounded-full pl-4 pr-9 text-md outline-none cursor-pointer",
            "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]",
            "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]",
            "hover:bg-[var(--color-ivory-300)]/70 dark:hover:bg-[var(--color-night-600)]",
            "focus:ring-2 focus:ring-[var(--color-ok)]/40 transition-colors duration-[var(--duration-fast)]",
          )}
        >
          {!known && <option value={v}>{t(`${v}분`, `${v} min`)}</option>}
          {LOCK_CHOICES.map((c) => (
            <option key={c.mins} value={c.mins}>
              {t(c.ko, c.en)}
            </option>
          ))}
        </select>
        <ChevronDown size={14} aria-hidden className="pointer-events-none absolute right-3 text-[var(--color-ink-500)] dark:text-[var(--color-night-ink-soft)]" />
      </div>
    </div>
  );
}

/** 언어 선택 행 — 고른 즉시 저장하고 창을 새 언어로 다시 읽는다.
 *
 *  "저장하고 닫기"에 묶지 않는다: 언어는 폼 값이 아니라 앱 관리 필드고(자동 시작·업데이트
 *  확인과 같은 결), 저장 버튼을 누르기 전까지 옛 언어로 남아 있으면 뭘 고른 건지 알 수 없다.
 *  저장이 실패하면 언어를 바꾸지 않고 그 자리에서 말해 준다 — 화면만 바뀌고 다음 실행에
 *  되돌아오는 게 제일 나쁘다. */
/** 둘~셋 중 하나 고르기(언어·화면 모드·표시 통화) — 알약 안의 알약. */
export function Segmented({
  options,
  value,
  onPick,
  disabled,
}: {
  options: { value: string; label: string }[];
  value: string | null;
  onPick: (v: string) => void;
  disabled?: boolean;
}) {
  return (
    <div className="shrink-0 flex gap-1 p-1 rounded-[var(--radius-pill)] bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-900)]">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          onClick={() => onPick(o.value)}
          aria-pressed={o.value === value}
          disabled={disabled}
          className={cn(
            "h-7 px-3 rounded-[var(--radius-pill)] text-sm",
            "transition-colors duration-[var(--duration-base)]",
            "disabled:opacity-40 disabled:cursor-not-allowed",
            o.value === value
              ? "bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-700)] text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)] shadow-[var(--shadow-soft)]"
              : "text-[var(--color-ink-500)] hover:text-[var(--color-ink-700)]",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

type Theme = "system" | "light" | "dark";

/** 화면 모드 — 저장 단추와 무관하게 바로 적용(메뉴바 토글과 같은 앱 관리 칸). 모든 창이 같이 바뀐다. */
export function ThemeRow() {
  const [theme, setTheme] = useState<Theme | null>(null);
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);

  useEffect(() => {
    let live = true;
    invoke<Theme>("get_theme")
      .then((v) => {
        if (live) {
          setTheme(v);
          setFailed(false);
        }
      })
      .catch(() => {
        if (live) setFailed(true);
      });
    return () => {
      live = false;
    };
  }, []);

  async function pick(next: Theme) {
    if (theme === null || next === theme || busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    const before = theme;
    setTheme(next);
    setFailed(false);
    try {
      await invoke("set_theme", { theme: next });
    } catch {
      setFailed(true);
      await invoke<Theme>("get_theme")
        .then(setTheme)
        .catch(() => setTheme(before));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <div className="min-w-0 pr-3">
        <p className="text-md">{t("화면 모드", "Appearance")}</p>
        {failed && (
          <p className="mt-0.5 text-sm leading-snug text-[var(--color-danger)]">
            {t("화면 모드를 읽거나 저장하지 못했습니다.", "Couldn't read or save appearance.")}
          </p>
        )}
      </div>
      <Segmented
        options={[
          { value: "system", label: t("시스템", "System") },
          { value: "light", label: t("라이트", "Light") },
          { value: "dark", label: t("다크", "Dark") },
        ]}
        value={theme}
        onPick={(v) => void pick(v as Theme)}
        disabled={busy || theme === null}
      />
    </div>
  );
}

export function LanguageRow({ dirty }: { dirty: boolean }) {
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const current = lang();

  function pick(next: Lang) {
    if (next === current || busy || dirty) return;
    setBusy(true);
    setFailed(false);
    // 성공하면 창을 다시 읽으므로 이 컴포넌트는 그대로 사라진다(busy 를 되돌릴 필요 없음).
    chooseLang(next, "settings:app").catch(() => {
      setBusy(false);
      setFailed(true);
    });
  }

  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <div className="min-w-0 pr-3">
        <p className="text-md">{t("언어", "Language")}</p>
        {(failed || dirty) && (
          <p
            className={cn(
              "mt-0.5 text-sm leading-snug",
              failed ? "text-[var(--color-danger)]" : "text-[var(--color-ink-300)]",
            )}
          >
            {failed
              ? t("언어를 저장하지 못했습니다. 그대로 뒀습니다.", "Couldn't save the language, so nothing changed.")
              : t("저장하지 않은 변경이 있습니다. 저장 후 다시 시도해 주십시오.", "You have unsaved changes. Please save and try again.")}
          </p>
        )}
      </div>
      <Segmented
        options={[
          { value: "ko", label: "한국어" },
          { value: "en", label: "English" },
        ]}
        value={current}
        onPick={(v) => pick(v as Lang)}
        disabled={dirty}
      />
    </div>
  );
}

/** 우선순위 수수료 — 사람이 보내는 송금(SOL·USDC)에 수수료를 조금 더 얹는 단계. 폼 값이라 «저장» 을 눌러야 적용된다.
 *  더 내는 돈은 단계마다 정해진 값이고(백엔드 `send/priority.rs`), 보내기 시트가 보낼 때마다 수수료를 다시 보여 준다. */
export function PriorityFeeRow({ value, onChange }: { value: string | undefined; onChange: (v: string) => void }) {
  return (
    <div className="flex items-center justify-between px-4 py-3.5">
      <div className="min-w-0 pr-3">
        <div className="flex items-center gap-1.5">
          <p className="text-md">{t("우선순위 수수료", "Priority fee")}</p>
          <HelpTip label={t("우선순위 수수료", "Priority fee")} topic="priority-fee">
            <p>
              {t(
                "솔라나 네트워크가 혼잡할 때 직접 보내기가 먼저 처리되도록 소량의 SOL 수수료를 조금 더 얹는 설정입니다.",
                "Adds a small extra SOL tip so your manual sends clear faster when Solana is busy.",
              )}
            </p>
            <p>
              {t(
                "평소에는 «없음»으로 두셔도 충분하며, AI의 x402 결제에는 적용되지 않습니다.",
                "Leaving it Off is fine normally. It does not apply to AI x402 payments.",
              )}
            </p>
          </HelpTip>
        </div>
        <p className="mt-0.5 text-sm leading-snug text-[var(--color-ink-500)]">
          {t(
            "네트워크가 붐빌 때 보내기가 밀리지 않도록 수수료를 조금 더 냅니다.",
            "Pays a slightly higher fee so sends don't stall when the network is busy.",
          )}
        </p>
      </div>
      <Segmented
        options={[
          { value: "off", label: t("없음", "Off") },
          { value: "normal", label: t("보통", "Normal") },
          { value: "fast", label: t("빠름", "Fast") },
        ]}
        value={value ?? "off"}
        onPick={onChange}
      />
    </div>
  );
}

/** 단위가 붙는 숫자 입력 — 단위를 필드 안 오른쪽에 고정해 표기·정렬을 통일한다.
 *  전엔 라벨에 "(USDC)" "(분)" 처럼 괄호로 섞여 붙어 있었다. */
export function UnitInput({
  label,
  unit,
  value,
  onChange,
  intOnly = false,
}: {
  label: string;
  unit: string;
  value: string;
  onChange: (v: string) => void;
  intOnly?: boolean;
}) {
  return (
    <label className="block">
      <span className="text-sm text-[var(--color-ink-500)]">{label}</span>
      <span className="relative block mt-1.5">
        <input
          value={value}
          onChange={(e) => onChange(e.target.value)}
          inputMode={intOnly ? "numeric" : "decimal"}
          className={cn(inputBase, "num text-md pr-14")}
        />
        <span
          aria-hidden
          className="pointer-events-none absolute right-3.5 top-1/2 -translate-y-1/2 text-sm text-[var(--color-ink-300)]"
        >
          {unit}
        </span>
      </span>
    </label>
  );
}

export function LimitGroup({
  token,
  single,
  daily,
  onSingle,
  onDaily,
}: {
  token: string;
  single: string;
  daily: string;
  onSingle: (v: string) => void;
  onDaily: (v: string) => void;
}) {
  return (
    <div className="grid grid-cols-2 gap-3">
      <UnitInput label={t("결제당 한도", "Per payment")} unit={token} value={single} onChange={onSingle} />
      <UnitInput label={t("하루 한도", "Per day")} unit={token} value={daily} onChange={onDaily} />
    </div>
  );
}
