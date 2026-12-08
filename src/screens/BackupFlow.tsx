// 시드 백업 플로우.
// onboard: 새 지갑 생성 직후 (비번 보유) → 안내 → 12단어 → 확인 퀴즈
// review:  나중에 다시 보기 → 비번 입력 → 안내 → 12단어 → 확인(퀴즈 없음)

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { Eye, KeyRound, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import {
  cardBase,
  flatCard,
  enter,
  pageShell,
  primaryBtn,
  secondaryBtn,
  ScreenHeader,
  shell,
  FlowIcon,
  PwInput,
} from "@/components/ui";
import { holdLangReload, t } from "@/lib/i18n";
import { isWindow } from "@/lib/win";
import { RailPage } from "@/components/win";
import { BackupGuide, BackupQuiz, BackupWordsStep, makeChallenges, type Challenge } from "./backup/BackupParts";

type BackupStep = "password" | "intro" | "words" | "verify";

export function BackupFlow({
  mode,
  initialPassword,
  onPasswordConsumed,
  onComplete,
  onExit,
}: {
  mode: "onboard" | "review";
  initialPassword?: string;
  onPasswordConsumed?: () => void;
  onComplete: () => void;
  onExit: () => void;
}) {
  const [step, setStep] = useState<BackupStep>(initialPassword ? "intro" : "password");
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [markError, setMarkError] = useState<string | null>(null);
  const [words, setWords] = useState<string[] | null>(null);
  const [revealed, setRevealed] = useState(false);
  const [challenges, setChallenges] = useState<Challenge[] | null>(null);
  const revealSeq = useRef(0);
  const busyRef = useRef(false);
  // 가져온 지갑은 15~24단어일 수 있다 — 복호화 전엔 모르니 그때만 「단어」로 부른다.
  const n = words?.length ?? 12;

  const clearSecrets = useCallback(
    (resetToPassword = false) => {
      revealSeq.current += 1;
      busyRef.current = false;
      setBusy(false);
      setPw("");
      setWords(null);
      setChallenges(null);
      setRevealed(false);
      onPasswordConsumed?.();
      if (resetToPassword) {
        setError(null);
        setMarkError(null);
        setStep("password");
      }
    },
    [onPasswordConsumed],
  );

  useEffect(() => holdLangReload(), []);

  // 창 숨김(닫기 버튼 · ⌘W) 시 민감한 복구 문구·퀴즈·비밀번호를 즉시 폐기하고 비밀번호 단계로 되돌린다.
  // 다른 앱으로 포커스가 넘어가면(blur) 표시 중인 복구 단어만 가려 화면 노출을 막는다.
  useEffect(() => {
    const onVis = () => {
      if (document.hidden) clearSecrets(true);
    };
    const onBlur = () => {
      setRevealed(false);
      setChallenges(null);
      setStep((cur) => (cur === "verify" ? "words" : cur));
    };
    document.addEventListener("visibilitychange", onVis);
    window.addEventListener("blur", onBlur);
    return () => {
      document.removeEventListener("visibilitychange", onVis);
      window.removeEventListener("blur", onBlur);
    };
  }, [clearSecrets]);

  const reveal = useCallback(async (password: string, nextStep: BackupStep = "intro") => {
    if (!password || busyRef.current) return;
    const req = ++revealSeq.current;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    setPw("");
    try {
      const w = await invoke<string[]>("reveal_mnemonic", { password });
      if (revealSeq.current !== req || document.hidden) return;
      setWords(w);
      setStep(nextStep);
    } catch (e) {
      if (revealSeq.current !== req) return;
      setError(String(e));
      setStep("password");
    } finally {
      if (revealSeq.current === req) {
        busyRef.current = false;
        setBusy(false);
      }
    }
  }, []);

  async function finish() {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setMarkError(null);
    try {
      await invoke("mark_backed_up");
      clearSecrets(false);
      onComplete();
    } catch (e) {
      setMarkError(String(e));
      busyRef.current = false;
      setBusy(false);
    }
  }

  function exitClean() {
    clearSecrets(false);
    onExit();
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
              disabled={busy}
              onEnter={() => pw && !busy && void reveal(pw)}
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
                const pass = initialPassword;
                onPasswordConsumed?.();
                void reveal(pass, "words");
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
        <BackupWordsStep
          words={words}
          n={n}
          revealed={revealed}
          onToggleReveal={() => setRevealed((v) => !v)}
          onReveal={() => setRevealed(true)}
          mode={mode}
          busy={busy}
          onStartQuiz={() => {
            setChallenges(makeChallenges(words));
            setStep("verify");
          }}
          onFinish={() => void finish()}
        />
      )}

      {/* 3) 확인 퀴즈 (onboard 전용) */}
      {step === "verify" && challenges && (
        <BackupQuiz challenges={challenges} busy={busy} onPass={() => void finish()} onBack={() => setStep("words")} />
      )}

      {markError && (
        <div className="mt-4 space-y-2">
          <p className="text-sm text-[var(--color-danger)] break-all">
            {t("단어 확인은 마쳤지만 백업 완료 표식을 저장하지 못했습니다: ", "Words were verified, but saving the backup flag failed: ")}
            {markError}
          </p>
          <div className="grid grid-cols-2 gap-2">
            <button type="button" onClick={() => void finish()} disabled={busy} className={primaryBtn}>
              {t("다시 저장", "Retry save")}
            </button>
            <button type="button" onClick={exitClean} disabled={busy} className={secondaryBtn}>
              {t("나중에 저장", "Continue anyway")}
            </button>
          </div>
        </div>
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
        onClose={exitClean}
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
