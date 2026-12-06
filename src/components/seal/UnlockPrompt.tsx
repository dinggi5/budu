import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence } from "framer-motion";
import { Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { setUnlockAsker } from "@/lib/sealUnlock";
import { primaryBtn, secondaryBtn, PwInput, FieldHint } from "@/components/ui";
import { SealOverlay } from "./SealOverlay";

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
        <SealOverlay key="unlock" label={t("잠금 해제", "Unlock")} active={open} inert={suspended}>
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
        </SealOverlay>
      )}
    </AnimatePresence>
  );
}
