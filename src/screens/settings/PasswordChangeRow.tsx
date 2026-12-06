// 설정 «보안» 안의 비밀번호 변경 — 기존 비밀번호 확인 후 새 비밀번호로 wallet.enc 를 원자적으로 재암호화한다.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, KeyRound, Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { notifySync } from "@/lib/sync";
import { primaryBtn, PwInput, secondaryBtn } from "@/components/ui";

export function PasswordChangeRow() {
  const [open, setOpen] = useState(false);
  const [curPw, setCurPw] = useState("");
  const [newPw, setNewPw] = useState("");
  const [newPw2, setNewPw2] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [done, setDone] = useState(false);

  function reset() {
    setCurPw("");
    setNewPw("");
    setNewPw2("");
    setErr(null);
  }

  // 창 숨김 시 입력 중인 비밀번호를 즉시 지운다.
  useEffect(() => {
    if (!open) return;
    const onVis = () => {
      if (document.hidden) {
        setCurPw("");
        setNewPw("");
        setNewPw2("");
      }
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, [open]);

  async function submit() {
    if (busy) return;
    if (!curPw) {
      setErr(t("현재 비밀번호를 입력해 주십시오.", "Enter your current password."));
      return;
    }
    if (newPw.length < 8) {
      setErr(t("새 비밀번호는 8자 이상이어야 합니다.", "New password must be at least 8 characters."));
      return;
    }
    if (newPw !== newPw2) {
      setErr(t("새 비밀번호가 서로 다릅니다.", "New passwords don't match."));
      return;
    }
    const c = curPw;
    const n = newPw;
    setBusy(true);
    setErr(null);
    setDone(false);
    try {
      await invoke("change_password", { currentPassword: c, newPassword: n });
      reset();
      setOpen(false);
      setDone(true);
      notifySync();
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mt-6 pt-5 border-t border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]">
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <p className="text-md text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
            {t("비밀번호 변경", "Change password")}
          </p>
          <p className="mt-0.5 text-sm leading-relaxed text-[var(--color-ink-500)]">
            {t(
              "복구 단어로 다시 복원하지 않고도 지갑 비밀번호를 바로 바꿀 수 있습니다.",
              "Update your wallet password without restoring from your recovery phrase.",
            )}
          </p>
        </div>
        {!open && (
          <button
            type="button"
            onClick={() => {
              reset();
              setDone(false);
              setOpen(true);
            }}
            className={cn(secondaryBtn, "shrink-0 h-8 px-3 text-sm")}
          >
            <KeyRound size={13} />
            {t("변경하기", "Change")}
          </button>
        )}
      </div>

      {done && !open && (
        <p className="mt-2.5 inline-flex items-center gap-1.5 text-sm text-[var(--color-ok)]">
          <Check size={13} />
          {t("비밀번호를 변경했습니다. 열려 있던 자율 결제 세션은 안전을 위해 잠겼습니다.", "Password updated. Any unlocked autopay session was locked for safety.")}
        </p>
      )}

      {open && (
        <div className="mt-4 flex flex-col gap-2.5 max-w-sm">
          <PwInput
            value={curPw}
            onChange={setCurPw}
            placeholder={t("현재 비밀번호", "Current password")}
            autoFocus
            disabled={busy}
          />
          <PwInput
            value={newPw}
            onChange={setNewPw}
            placeholder={t("새 비밀번호 (8자 이상)", "New password (8+ characters)")}
            disabled={busy}
          />
          <PwInput
            value={newPw2}
            onChange={setNewPw2}
            placeholder={t("새 비밀번호 확인", "Confirm new password")}
            disabled={busy}
            onEnter={() => void submit()}
          />
          {err && <p className="text-sm text-[var(--color-danger)] break-all">{err}</p>}
          <div className="mt-1 flex items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                reset();
                setOpen(false);
              }}
              className={cn(secondaryBtn, "h-9 px-4")}
            >
              {t("취소", "Cancel")}
            </button>
            <button
              type="button"
              disabled={busy || !curPw || newPw.length < 8 || !newPw2}
              onClick={() => void submit()}
              className={cn(primaryBtn, "h-9 px-4")}
            >
              {busy && <Loader2 size={14} className="animate-spin" />}
              {t("비밀번호 저장", "Save password")}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
