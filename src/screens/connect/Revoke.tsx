// 에이전트 키 회수.

import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Loader2 } from "lucide-react";
import { withUnlock } from "@/lib/sealUnlock";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import type { AgentId } from "@/lib/types";
import { Eyebrow, GhostButton, inkSoft, muted } from "@/components/win";

/** 키 회수 — 키 파일과 등록부에서 지운다. 떠 있는 연결도 다음 요청부터 키 없는 연결이 된다. */
export function Revoke({ id, name, onChanged }: { id: AgentId; name: string; onChanged: () => void }) {
  const [ask, setAsk] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const busyRef = useRef(false);

  const go = async () => {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setErr(null);
    try {
      await withUnlock(() => invoke("revoke_agent_key", { id }));
      setAsk(false);
      onChanged();
    } catch (e) {
      setErr(String(e));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  };
  return (
    <div className="mt-10">
      <Eyebrow className="mb-1">{t("AI 에이전트 키", "AI agent key")}</Eyebrow>
      {ask ? (
        <>
          <p className={cn("text-md leading-relaxed max-w-[640px]", inkSoft)}>
            {t(
              `${name}의 AI 에이전트 키를 지우시겠습니까? 에이전트 키가 없는 AI는 자동 결제와 AI 예산을 쓸 수 없습니다(이미 열린 프로젝트 예산은 별도). 회수 후 새 키를 만들 수 있습니다.`,
              `Delete ${name}'s AI agent key? Without a key, autopay and mandates don't apply (open project budgets are separate). You can make a new key after revoking.`,
            )}
          </p>
          <div className="mt-3 flex items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void go()}
              className="inline-flex items-center gap-1.5 h-9 px-4 rounded-full text-md font-semibold bg-[var(--color-danger)] text-[var(--color-danger-fg)] hover:opacity-90 transition-opacity disabled:opacity-50"
            >
              {busy && <Loader2 size={13} className="animate-spin" />}
              {t("키 회수", "Revoke key")}
            </button>
            <button type="button" disabled={busy} onClick={() => setAsk(false)} className={cn("h-9 px-3 text-md disabled:opacity-40", muted)}>
              {t("취소", "Cancel")}
            </button>
          </div>
        </>
      ) : (
        <GhostButton onClick={() => setAsk(true)}>{t("키 회수", "Revoke key")}</GhostButton>
      )}
      {err && <p className="mt-2 text-sm text-[var(--color-danger)] break-words">{err}</p>}
    </div>
  );
}
