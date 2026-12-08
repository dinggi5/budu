import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence } from "framer-motion";
import { Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { useClearOnHidden } from "@/lib/privacy";
import { notifySync } from "@/lib/sync";
import { isWindow } from "@/lib/win";
import { withUnlock } from "@/lib/sealUnlock";
import { primaryBtn, secondaryBtn, PwInput, FieldHint } from "@/components/ui";
import { SealOverlay } from "./SealOverlay";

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
  useClearOnHidden(() => setPw(""));
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const busyRef = useRef(false);
  const reviewedRef = useRef<{ check: SealCheck; agentSnap: string | null } | null>(null);

  const load = useCallback(() => {
    Promise.all([invoke<SealCheck>("seal_check"), readAgentKeysSnap()])
      .then(([c, snap]) => {
        const nextCheck = c.state === "ok" ? null : c;
        const nextSnap = c.state === "ok" ? null : snap;
        const rev = reviewedRef.current;
        if (rev) {
          const same =
            nextCheck !== null &&
            nextCheck.state === rev.check.state &&
            (nextCheck.digest ?? null) === (rev.check.digest ?? null) &&
            JSON.stringify(nextCheck.items) === JSON.stringify(rev.check.items) &&
            (rev.agentSnap === null || nextSnap === null || rev.agentSnap === nextSnap);
          if (!same) {
            reviewedRef.current = null;
            setAsking(false);
            setPw("");
            if (nextCheck !== null) {
              setErr(
                t(
                  "검토하는 사이 설정이나 에이전트 키가 다시 바뀌었습니다. 새 변경 내용을 확인한 뒤 다시 진행해 주십시오.",
                  "Settings or agent keys changed again while you were reviewing. Check the updated changes and try again.",
                ),
              );
            }
          }
        }
        setCheck(nextCheck);
        setAgentSnap(nextSnap);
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
    const rev = reviewedRef.current;
    if (!pw || busyRef.current || !rev) return;
    const pass = pw;
    const reviewed = rev.check;
    const reviewedAgents = rev.agentSnap;
    setPw("");
    void act(async () => {
      if (!(await verifyUnchanged(reviewed, reviewedAgents))) {
        reviewedRef.current = null;
        return;
      }
      await invoke("seal_accept", { password: pass, expectedDigest: reviewed.digest ?? null });
      reviewedRef.current = null;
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
        <SealOverlay key="seal" label={t("설정 변조 위험", "Settings tampering risk")} active={!!check} inert={suspended}>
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
                <button type="button" className={secondaryBtn} disabled={busy} onClick={() => { reviewedRef.current = null; setAsking(false); setPw(""); setErr(null); }}>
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
                <button type="button" className={secondaryBtn} disabled={busy} onClick={() => { reviewedRef.current = { check, agentSnap }; setAsking(true); setErr(null); }}>
                  {t("바뀐 값 사용", "Use new values")}
                </button>
              </div>
            </>
          )}
        </SealOverlay>
      )}
    </AnimatePresence>
  );
}
