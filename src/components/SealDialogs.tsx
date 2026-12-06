// 설정 보호의 두 창 — 평소엔 아무것도 안 보인다.
//   SealAlert    앱 밖에서 설정이 느슨해졌을 때(큰 창만). [되돌리기] / [바뀐 값 사용](비밀번호).
//                보호 기록이 지워졌으면 되돌릴 값이 없다 — 알리고 지금 값을 보여 준 뒤 [닫기] 하나. 닫으면 지금 값을 새 기준으로
//                서명한다(잠겨 있으면 비밀번호 창부터 — `seal_adopt` + `withUnlock`).
//   UnlockPrompt 잠긴 채 보호 대상 설정을 바꾸려 할 때 — 비밀번호로 세션을 풀고 그 일을 다시 한다(`lib/sealUnlock`).

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import { Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { notifySync } from "@/lib/sync";
import { isWindow } from "@/lib/win";
import { setUnlockAsker, withUnlock } from "@/lib/sealUnlock";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { modalCard, modalOverlay, primaryBtn, secondaryBtn, PwInput, FieldHint } from "@/components/ui";

type SealItem = { label: string; before: string; after: string };
export type SealCheck = { state: "ok" | "changed" | "missing"; items: SealItem[]; digest?: string };
type AgentKeySnap = { id: string; registered: boolean; key_tail: string };

async function readAgentKeysSnap(): Promise<string | null> {
  try {
    const list = await invoke<AgentKeySnap[]>("get_agents");
    return JSON.stringify(list.map((a) => [a.id, a.registered, a.key_tail]));
  } catch {
    return null;
  }
}

function Overlay({
  children,
  label,
  active,
  inert = false,
}: {
  children: React.ReactNode;
  label: string;
  active: boolean;
  inert?: boolean;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useFocusTrap(ref, active && !inert);
  return (
    <motion.div
      inert={inert ? true : undefined}
      className={modalOverlay}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.18 }}
    >
      <motion.div
        ref={ref}
        tabIndex={-1}
        role="alertdialog"
        aria-modal="true"
        aria-label={label}
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0, y: 6 }}
        transition={{ duration: 0.2, ease: [0.4, 0, 0.2, 1] }}
        className={cn(modalCard, "px-6 py-6 outline-none")}
      >
        {children}
      </motion.div>
    </motion.div>
  );
}

export function SealAlert({
  onOpenChange,
  suspended = false,
}: {
  onOpenChange?: (open: boolean) => void;
  suspended?: boolean;
}) {
  const [check, setCheck] = useState<SealCheck | null>(null);
  const [agentSnap, setAgentSnap] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const busyRef = useRef(false);

  const load = useCallback(() => {
    Promise.all([invoke<SealCheck>("seal_check"), readAgentKeysSnap()])
      .then(([c, snap]) => {
        setCheck(c.state === "ok" ? null : c);
        setAgentSnap(c.state === "ok" ? null : snap);
      })
      .catch((e) => {
        setErr(t(`설정 보호 상태를 확인하지 못했습니다: ${String(e)}`, `Couldn't check settings protection: ${String(e)}`));
      });
  }, []);

  useEffect(() => {
    if (!isWindow) return;
    load();
    const un = listen("seal-changed", load);
    window.addEventListener("focus", load);
    return () => {
      void un.then((f) => f());
      window.removeEventListener("focus", load);
    };
  }, [load]);

  useEffect(() => {
    onOpenChange?.(isWindow && check !== null);
    return () => onOpenChange?.(false);
  }, [check, onOpenChange]);

  if (!isWindow) return null;

  /** 사용자가 검토한 `reviewed` 스냅샷(및 등록된 에이전트 키 스냅샷)과 실행 직전 상태가 일치할 때만 서명/채택을 진행한다. */
  async function verifyUnchanged(reviewed: SealCheck | null, reviewedAgents: string | null): Promise<boolean> {
    if (!reviewed) return false;
    const [latest, latestAgents] = await Promise.all([invoke<SealCheck>("seal_check"), readAgentKeysSnap()]);
    if (latest.state === "ok") {
      setCheck(null);
      setAgentSnap(null);
      setAsking(false);
      setPw("");
      return false;
    }
    const keysChanged = reviewedAgents !== null && latestAgents !== null && latestAgents !== reviewedAgents;
    const digestChanged = (reviewed.digest ?? null) !== (latest.digest ?? null);
    if (latest.state !== reviewed.state || digestChanged || JSON.stringify(latest.items) !== JSON.stringify(reviewed.items) || keysChanged) {
      setCheck(latest);
      setAgentSnap(latestAgents);
      setAsking(false);
      setPw("");
      setErr(
        t(
          "검토하는 사이 설정이나 에이전트 키가 다시 바뀌었습니다. 새 변경 내용을 확인한 뒤 다시 진행해 주십시오.",
          "Settings or agent keys changed again while you were reviewing. Check the updated changes and try again.",
        ),
      );
      return false;
    }
    return true;
  }

  async function act(fn: () => Promise<unknown>) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setErr(null);
    try {
      await fn();
      setAsking(false);
      setPw("");
      notifySync();
      load();
    } catch (e) {
      setErr(String(e));
      load();
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  function submitAccept() {
    if (!pw || busyRef.current || !check) return;
    const pass = pw;
    const reviewed = check;
    const reviewedAgents = agentSnap;
    setPw("");
    void act(async () => {
      if (!(await verifyUnchanged(reviewed, reviewedAgents))) return;
      await invoke("seal_accept", { password: pass, expectedDigest: reviewed.digest ?? null });
    });
  }

  function submitAdopt() {
    if (busyRef.current || !check) return;
    const reviewed = check;
    const reviewedAgents = agentSnap;
    void act(() =>
      withUnlock(async () => {
        // 잠금 해제 비밀번호 입력 도중 설정·에이전트 키가 바뀌었으면 재시도에서도 채택하지 않고 다시 검토하게 한다.
        if (!(await verifyUnchanged(reviewed, reviewedAgents))) return;
        await invoke("seal_adopt", { expectedDigest: reviewed.digest ?? null });
      }),
    );
  }

  const missing = check?.state === "missing";
  return (
    <AnimatePresence>
      {check && (
        <Overlay key="seal" label={t("설정 변조 위험", "Settings tampering risk")} active={!!check} inert={suspended}>
          <p className="text-md font-semibold leading-relaxed">
            <span className="text-[var(--color-danger)]">{t("(변조 위험) ", "(Tampering risk) ")}</span>
            {t("앱 외부에서 앱 설정을 강제로 바꿨습니다.", "The app's settings were changed from outside the app.")}
          </p>
          <p className="mt-3 text-md text-[var(--color-ink-500)]">
            {missing
              ? t(
                  "보호 기록이 지워져 무엇이 바뀌었는지 알 수 없습니다. 지금 값은 다음과 같습니다.",
                  "The protection record was deleted, so we can't tell what changed. The current values are:",
                )
              : t("바뀐 값은 다음과 같습니다.", "Here's what changed.")}
          </p>
          <ul className="mt-2 flex max-h-56 flex-col gap-1.5 overflow-y-auto text-md">
            {check.items.map((it, i) => (
              <li key={i} className="text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] break-all">
                · {it.label}
                {it.after ? (
                  <span className="num text-[var(--color-ink-500)]">
                    {"  "}
                    {it.before ? `${it.before} → ` : ""}
                    <span className="text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">{it.after}</span>
                  </span>
                ) : null}
              </li>
            ))}
          </ul>
          <p className="mt-4 text-md leading-relaxed text-[var(--color-ink-500)]">
            {missing ? (
              t(
                "닫으면 지금 값을 새 기준으로 삼고, 멈췄던 자율 결제를 다시 엽니다.",
                "Closing makes these values the new baseline and resumes autopay.",
              )
            ) : (
              <>
                {t(
                  "만약 사용자 님이 바꾼 것이 아니라면, 즉시 되돌리기를 눌러 주시기 바랍니다.",
                  "If you didn't make this change, press Restore right away.",
                )}
                <br />
                {t("확인하기 전까지 자율 결제는 멈춥니다.", "Autopay stays paused until you confirm.")}
              </>
            )}
          </p>

          {missing ? (
            <>
              {err && <FieldHint>{err}</FieldHint>}
              <div className="mt-5">
                <button
                  type="button"
                  className={cn(primaryBtn, "h-10 w-full")}
                  disabled={busy}
                  onClick={submitAdopt}
                >
                  {busy && <Loader2 size={15} className="animate-spin" />}
                  {t("닫기", "Close")}
                </button>
              </div>
            </>
          ) : asking ? (
            <div className="mt-5">
              <PwInput
                value={pw}
                onChange={setPw}
                placeholder={t("지갑 비밀번호", "Wallet password")}
                autoFocus
                disabled={busy}
                onEnter={submitAccept}
              />
              {err && <FieldHint>{err}</FieldHint>}
              <div className="mt-3 grid grid-cols-2 gap-2">
                <button type="button" className={secondaryBtn} disabled={busy} onClick={() => { setAsking(false); setPw(""); setErr(null); }}>
                  {t("취소", "Cancel")}
                </button>
                <button type="button" className={cn(primaryBtn, "h-10")} disabled={busy || !pw} onClick={submitAccept}>
                  {busy && <Loader2 size={15} className="animate-spin" />}
                  {t("바뀐 값 사용", "Use new values")}
                </button>
              </div>
            </div>
          ) : (
            <>
              {err && <FieldHint>{err}</FieldHint>}
              <div className="mt-5 grid grid-cols-2 gap-2">
                <button type="button" autoFocus className={cn(primaryBtn, "h-10")} disabled={busy} onClick={() => void act(() => withUnlock(() => invoke("seal_revert")))}>
                  {busy && <Loader2 size={15} className="animate-spin" />}
                  {t("되돌리기", "Restore")}
                </button>
                <button type="button" className={secondaryBtn} disabled={busy} onClick={() => { setAsking(true); setErr(null); }}>
                  {t("바뀐 값 사용", "Use new values")}
                </button>
              </div>
            </>
          )}
        </Overlay>
      )}
    </AnimatePresence>
  );
}

type PendingAsk = { id: number; resolve: (ok: boolean) => void };

export function UnlockPrompt({
  onOpenChange,
  suspended = false,
}: {
  onOpenChange?: (open: boolean) => void;
  suspended?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [pw, setPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const busyRef = useRef(false);
  const nextId = useRef(1);
  // 동시 보호 작업 요청을 큐로 직렬화 — 앞선 인증 성공이 뒤의 다른 요청을 승인하지 못하게 한다.
  const queue = useRef<PendingAsk[]>([]);
  const active = useRef<PendingAsk | null>(null);

  const showNext = useCallback(() => {
    if (active.current) return;
    const head = queue.current.shift() ?? null;
    active.current = head;
    if (head) {
      setPw("");
      setErr(null);
      setOpen(true);
    } else {
      setOpen(false);
    }
  }, []);

  useEffect(() => {
    setUnlockAsker(
      () =>
        new Promise<boolean>((resolve) => {
          queue.current.push({ id: nextId.current++, resolve });
          showNext();
        }),
    );
    return () => {
      setUnlockAsker(null);
      active.current?.resolve(false);
      active.current = null;
      for (const item of queue.current) item.resolve(false);
      queue.current = [];
    };
  }, [showNext]);

  useEffect(() => {
    onOpenChange?.(open);
    return () => onOpenChange?.(false);
  }, [open, onOpenChange]);

  function finish(target: PendingAsk | null, ok: boolean) {
    if (!target || active.current?.id !== target.id) return;
    active.current = null;
    setPw("");
    setErr(null);
    target.resolve(ok);
    showNext();
  }

  async function unlock() {
    const current = active.current;
    if (!pw || busyRef.current || !current) return;
    const pass = pw;
    busyRef.current = true;
    setBusy(true);
    setErr(null);
    setPw("");
    try {
      await invoke("unlock_session", { password: pass });
      finish(current, true);
    } catch (e) {
      if (active.current?.id === current.id) setErr(String(e));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  return (
    <AnimatePresence>
      {open && (
        <Overlay key="unlock" label={t("잠금 해제", "Unlock")} active={open} inert={suspended}>
          <p className="text-md font-semibold">{t("잠금을 해제하십시오", "Unlock to continue")}</p>
          <p className="mt-2 text-md leading-relaxed text-[var(--color-ink-500)]">
            {t("이 설정을 바꾸려면 비밀번호가 필요합니다.", "Changing this setting needs your password.")}
          </p>
          <div className="mt-4">
            <PwInput value={pw} onChange={setPw} placeholder={t("지갑 비밀번호", "Wallet password")} autoFocus disabled={busy} onEnter={() => void unlock()} />
            {err && <FieldHint>{err}</FieldHint>}
          </div>
          <div className="mt-4 grid grid-cols-2 gap-2">
            <button type="button" className={secondaryBtn} disabled={busy} onClick={() => finish(active.current, false)}>
              {t("취소", "Cancel")}
            </button>
            <button type="button" className={cn(primaryBtn, "h-10")} disabled={busy || !pw} onClick={() => void unlock()}>
              {busy && <Loader2 size={15} className="animate-spin" />}
              {t("잠금 해제", "Unlock")}
            </button>
          </div>
        </Overlay>
      )}
    </AnimatePresence>
  );
}
