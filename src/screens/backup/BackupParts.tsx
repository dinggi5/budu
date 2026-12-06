import { useState } from "react";
import { ArrowLeft, Check, Eye, EyeOff, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { primaryBtn } from "@/components/ui";
import { t } from "@/lib/i18n";
import { inkSoft } from "@/components/win";

export type Challenge = { index: number; answer: string; options: string[] };

function shuffle<T>(arr: T[]): T[] {
  const a = [...arr];
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** 12단어 중 3개를 골라 객관식 확인 문제를 만든다. 보기는 같은 시드의 다른 단어들. */
export function makeChallenges(words: string[]): Challenge[] {
  const idxs = shuffle(words.map((_, i) => i)).slice(0, 3).sort((a, b) => a - b);
  return idxs.map((index) => {
    const answer = words[index];
    const decoyPool = shuffle([...new Set(words.filter((w) => w !== answer))]);
    const options = shuffle([answer, ...decoyPool.slice(0, 3)]);
    return { index, answer, options };
  });
}

/** 큰 창 백업 왼쪽 단 — 12단어를 지키는 법 넷. */
export function BackupGuide() {
  // 설명 문장 없이 번호와 짧은 한 줄만 — 다른 왼쪽 목록과 같은 차분한 굵기·톤으로 맞춘다.
  const items = [
    t("종이에 적기", "Write it on paper"),
    t("스크린샷 저장 금지", "No screenshots"),
    t("클립보드 복사 금지", "No copying to the clipboard"),
    t("금고에 보관", "Keep it in a safe"),
  ];
  return (
    <ol className="flex flex-col gap-3">
      {items.map((h, i) => (
        <li key={h} className="flex items-center gap-3">
          <span className="num w-6 h-6 shrink-0 rounded-full grid place-items-center text-sm bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)] text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
            {i + 1}
          </span>
          <p className={cn("min-w-0 text-md", inkSoft)}>{h}</p>
        </li>
      ))}
    </ol>
  );
}

export function BackupWordsStep({
  words,
  n,
  revealed,
  onToggleReveal,
  onReveal,
  mode,
  busy,
  onStartQuiz,
  onFinish,
}: {
  words: string[];
  n: number;
  revealed: boolean;
  onToggleReveal: () => void;
  onReveal: () => void;
  mode: "onboard" | "review";
  busy: boolean;
  onStartQuiz: () => void;
  onFinish: () => void;
}) {
  return (
    <>
      <div className="flex items-center justify-between">
        <p className="text-sm text-[var(--color-ink-500)]">
          {t(`복구 시드 (${n}단어)`, `Recovery phrase (${n} words)`)}
        </p>
        <button
          type="button"
          onClick={onToggleReveal}
          className="inline-flex items-center gap-1.5 text-sm text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)] transition-colors"
        >
          {revealed ? <EyeOff size={13} /> : <Eye size={13} />}
          {revealed ? t("가리기", "Hide") : t("보기", "Show")}
        </button>
      </div>

      {/* 클립보드 경로를 두지 않는다 — 복사 버튼은 물론 드래그 선택도 막는다
          (select-none 상시). 클립보드에 들어간 시드는 클립보드 매니저가 디스크에 평문으로
          남기고, 유니버설 클립보드로 근처 아이폰·아이패드에 자동 전파된다 — "키는 이 맥을
          안 떠난다"는 약속이 조용히 깨지는 경로라 경고가 아니라 경로 제거로 막는다. */}
      <div className="relative mt-4">
        <div className={cn("grid grid-cols-2 gap-2 transition-all select-none", !revealed && "blur-sm")}>
          {words.map((w, i) => (
            <div
              key={i}
              className={cn(
                "flex items-center gap-2.5 h-11 px-3 rounded-[10px]",
                "bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]",
                "border border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]",
              )}
            >
              <span className="w-4 text-right num text-sm text-[var(--color-ink-300)]">{i + 1}</span>
              {/* 가린 상태에서는 복구 문구 원문을 DOM 에 올리지 않는다. */}
              <span className="text-md text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
                {revealed ? w : "••••••"}
              </span>
            </div>
          ))}
        </div>
        {!revealed && (
          <button
            type="button"
            onClick={onReveal}
            className="absolute inset-0 flex items-center justify-center text-md text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]"
          >
            <span className="inline-flex items-center gap-2 px-4 py-2 rounded-[var(--radius-pill)] bg-[var(--color-ivory-50)]/80 dark:bg-[var(--color-night-800)]/80 border border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]">
              <Eye size={14} /> {t("탭해서 보기", "Tap to reveal")}
            </span>
          </button>
        )}
      </div>

      <p className="mt-4 text-center text-sm leading-relaxed text-[var(--color-ink-300)]">
        {t(
          "번호 순서대로 종이에 적어 안전한 곳에 보관하세요.",
          "Write them on paper in numbered order and keep it somewhere safe.",
        )}
      </p>

      {mode === "onboard" ? (
        <button
          type="button"
          onClick={onStartQuiz}
          className={cn(primaryBtn, "mt-5")}
        >
          {t("적었습니다, 확인하기", "I wrote them down — check me")}
        </button>
      ) : (
        <button type="button" onClick={onFinish} disabled={busy} className={cn(primaryBtn, "mt-5")}>
          {busy ? <Loader2 size={15} className="animate-spin" /> : <Check size={15} />} {t("확인했습니다", "Done")}
        </button>
      )}
    </>
  );
}

export function BackupQuiz({
  challenges,
  busy,
  onPass,
  onBack,
}: {
  challenges: Challenge[];
  busy: boolean;
  onPass: () => void;
  onBack: () => void;
}) {
  const [qi, setQi] = useState(0);
  const [wrong, setWrong] = useState(false);
  const c = challenges[qi];

  function pick(opt: string) {
    if (busy) return;
    if (opt === c.answer) {
      setWrong(false);
      if (qi + 1 >= challenges.length) onPass();
      else setQi(qi + 1);
    } else {
      setWrong(true);
    }
  }

  return (
    <div>
      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={onBack}
          className="text-[var(--color-ink-300)] hover:text-[var(--color-ink-700)] transition-colors"
          aria-label={t("뒤로", "Back")}
        >
          <ArrowLeft size={16} />
        </button>
        <p className="text-sm text-[var(--color-ink-500)]">
          {t(
            `백업 확인 (${qi + 1}/${challenges.length})`,
            `Backup check (${qi + 1}/${challenges.length})`,
          )}
        </p>
      </div>

      <p className="mt-6 text-center text-md">
        {t(
          <>
            <span className="num text-[var(--color-ok)]">{c.index + 1}</span>번째 단어는?
          </>,
          <>
            Which word is <span className="num text-[var(--color-ok)]">#{c.index + 1}</span>?
          </>,
        )}
      </p>

      <div className="mt-5 grid grid-cols-2 gap-2">
        {c.options.map((opt) => (
          <button
            key={opt}
            type="button"
            onClick={() => pick(opt)}
            className={cn(
              "h-11 rounded-[var(--radius-card)] text-md",
              "border border-[var(--color-ivory-400)] dark:border-[var(--color-night-700)]",
              "bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]",
              "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]",
              "transition-all duration-[var(--duration-base)] ease-[cubic-bezier(0.4,0,0.2,1)]",
              "hover:border-[var(--color-ok)] hover:translate-y-[-1px]",
              "active:translate-y-0",
            )}
          >
            {opt}
          </button>
        ))}
      </div>

      {wrong && (
        <p className="mt-4 text-center text-sm text-[var(--color-danger)]">
          {t("틀렸습니다. 다시 확인하고 골라 주십시오.", "Not that one. Check your notes and pick again.")}
        </p>
      )}
    </div>
  );
}
