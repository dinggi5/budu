// 시드 백업 플로우.
// onboard: 새 지갑 생성 직후 (비번 보유) → 안내 → 12단어 → 확인 퀴즈
// review:  나중에 다시 보기 → 비번 입력 → 안내 → 12단어 → 확인(퀴즈 없음)

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { ArrowLeft, Check, Eye, EyeOff, KeyRound, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import {
  cardBase,
  flatCard,
  enter,
  pageShell,
  primaryBtn,
  ScreenHeader,
  shell,
  FlowIcon,
  PwInput,
} from "@/components/ui";
import { t } from "@/lib/i18n";
import { isWindow } from "@/lib/win";
import { RailPage, inkSoft } from "@/components/win";

/** 큰 창 백업 왼쪽 단 — 12단어를 지키는 법 넷. */
function BackupGuide() {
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

type BackupStep = "password" | "intro" | "words" | "verify";
type Challenge = { index: number; answer: string; options: string[] };

function shuffle<T>(arr: T[]): T[] {
  const a = [...arr];
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** 12단어 중 3개를 골라 객관식 확인 문제를 만든다. 보기는 같은 시드의 다른 단어들. */
function makeChallenges(words: string[]): Challenge[] {
  const idxs = shuffle(words.map((_, i) => i)).slice(0, 3).sort((a, b) => a - b);
  return idxs.map((index) => {
    const answer = words[index];
    const decoyPool = shuffle([...new Set(words.filter((w) => w !== answer))]);
    const options = shuffle([answer, ...decoyPool.slice(0, 3)]);
    return { index, answer, options };
  });
}

export function BackupFlow({
  mode,
  initialPassword,
  onComplete,
  onExit,
}: {
  mode: "onboard" | "review";
  initialPassword?: string;
  onComplete: () => void;
  onExit: () => void;
}) {
  const [step, setStep] = useState<BackupStep>(initialPassword ? "intro" : "password");
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [words, setWords] = useState<string[] | null>(null);
  const [revealed, setRevealed] = useState(false);
  const [challenges, setChallenges] = useState<Challenge[] | null>(null);
  // 가져온 지갑은 15~24단어일 수 있다 — 복호화 전엔 모르니 그때만 「단어」로 부른다.
  const n = words?.length ?? 12;

  const reveal = useCallback(async (password: string, nextStep: BackupStep = "intro") => {
    setBusy(true);
    setError(null);
    try {
      const w = await invoke<string[]>("reveal_mnemonic", { password });
      setWords(w);
      setStep(nextStep);
    } catch (e) {
      setError(String(e));
      setStep("password");
    } finally {
      setBusy(false);
    }
  }, []);

  // review 모드에서 창이 숨겨지면 메모리·DOM 의 복구 단어를 즉시 지우고 재인증으로 돌린다.
  useEffect(() => {
    if (mode !== "review") return;
    const onVis = () => {
      if (document.hidden) {
        setWords(null);
        setRevealed(false);
        setChallenges(null);
        setPw("");
        setStep("password");
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, [mode]);

  async function finish() {
    try {
      await invoke("mark_backed_up");
    } catch {
      /* 표시 실패해도 백업 자체는 됐으니 통과 */
    }
    onComplete();
  }

  const wideReview = isWindow && mode === "review";
  const steps = (
    <>
        {/* 0) 비번 입력 (review 진입 시) */}
        {step === "password" && (
          <>
            <FlowIcon><KeyRound size={22} /></FlowIcon>
            <h1 className="mt-5 text-center text-lg">
              {t("시드 키 보기", "Show your seed")}
            </h1>
            <p className="mt-2 text-center text-md leading-relaxed text-[var(--color-ink-500)]">
              {t("키를 복호화하려면 비밀번호가 필요합니다.", "Your password is needed to decrypt the key.")}
            </p>
            <div className="mt-7">
              <PwInput
                value={pw}
                onChange={setPw}
                placeholder={t("비밀번호", "Password")}
                autoFocus
                onEnter={() => pw && reveal(pw)}
              />
            </div>
            {error && <p className="mt-4 text-sm text-[var(--color-danger)] break-all">{error}</p>}
            <button type="button" onClick={() => reveal(pw)} disabled={!pw || busy} className={cn(primaryBtn, "mt-6")}>
              {busy ? <Loader2 size={15} className="animate-spin" /> : <Eye size={15} />}
              {t("단어 보기", "Show words")}
            </button>
          </>
        )}

        {/* 1) 안내 — onboard 에선 사용자가 직접 보기를 누를 때만 IPC 로 시드를 복호화한다 */}
        {step === "intro" && (
          <>
            <FlowIcon><KeyRound size={22} /></FlowIcon>
            <h1 className="mt-5 text-center text-lg">
              {t("복구 시드 백업", "Back up your recovery words")}
            </h1>
            {error && <p className="mt-4 text-sm text-[var(--color-danger)] break-all">{error}</p>}
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                if (words) {
                  setStep("words");
                } else if (initialPassword) {
                  void reveal(initialPassword, "words");
                } else {
                  setStep("password");
                }
              }}
              className={cn(primaryBtn, "mt-7")}
            >
              {busy ? <Loader2 size={15} className="animate-spin" /> : <Eye size={15} />}
              {t(`${n}단어 보기`, `Show the ${n} words`)}
            </button>
          </>
        )}

        {/* 2) 12단어 표시 */}
        {step === "words" && words && (
          <>
            <div className="flex items-center justify-between">
              <p className="text-sm text-[var(--color-ink-500)]">
                {t(`복구 시드 (${n}단어)`, `Recovery phrase (${n} words)`)}
              </p>
              <button
                type="button"
                onClick={() => setRevealed((v) => !v)}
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
                    <span className="text-md text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
                      {revealed ? w : "••••••"}
                    </span>
                  </div>
                ))}
              </div>
              {!revealed && (
                <button
                  type="button"
                  onClick={() => setRevealed(true)}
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
                onClick={() => {
                  setChallenges(makeChallenges(words));
                  setStep("verify");
                }}
                className={cn(primaryBtn, "mt-5")}
              >
                {t("적었습니다, 확인하기", "I wrote them down — check me")}
              </button>
            ) : (
              <button type="button" onClick={finish} className={cn(primaryBtn, "mt-5")}>
                <Check size={15} /> {t("확인했습니다", "Done")}
              </button>
            )}
          </>
        )}

        {/* 3) 확인 퀴즈 (onboard 전용) */}
        {step === "verify" && challenges && (
          <BackupQuiz challenges={challenges} onPass={finish} onBack={() => setStep("words")} />
        )}
    </>
  );
  // 큰 창 — 설정·도움말과 같은 틀: 왼쪽 회색 단 = 지키는 법, 오른쪽 = 단계. 카드·가운데 아이콘 없이 왼쪽 선에 맞춘다.
  if (wideReview) {
    return (
      <RailPage title={t("시드 백업", "Back up your words")} nav={<div className="px-3 pt-2"><BackupGuide /></div>}>
        <motion.div
          {...enter}
          className="max-w-[440px] [&_.flow-icon]:hidden [&_h1]:mt-0 [&_h1]:text-left [&_h1]:text-lg [&_h1]:font-semibold [&_p]:text-left"
        >
          {steps}
        </motion.div>
      </RailPage>
    );
  }
  return (
    <main className={mode === "review" ? pageShell : shell}>
      <ScreenHeader
        icon={<KeyRound size={12} />}
        title={t("시드 백업", "Back up your words")}
        onClose={onExit}
        closeLabel={mode === "onboard" ? t("나중에", "Later") : t("닫기", "Close")}
        railed={mode === "review"}
      />
      <motion.section
        {...enter}
        className={cn(
          mode === "review" ? flatCard : cardBase,
          "max-w-md px-8 py-9",
          mode === "review" &&
            "win:max-w-none win:[&_.flow-icon]:hidden win:[&_h1]:mt-0 win:[&_h1]:text-left win:[&_h1]:text-lg win:[&_h1]:font-semibold win:[&_p]:text-left",
        )}
      >
        {steps}
      </motion.section>
      <div />
    </main>
  );
}

function BackupQuiz({
  challenges,
  onPass,
  onBack,
}: {
  challenges: Challenge[];
  onPass: () => void;
  onBack: () => void;
}) {
  const [qi, setQi] = useState(0);
  const [wrong, setWrong] = useState(false);
  const c = challenges[qi];

  function pick(opt: string) {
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
