// 에이전트 키 회수.

import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { withUnlock } from "@/lib/sealUnlock";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import type { AgentId } from "@/lib/types";
import { Eyebrow, GhostButton, inkSoft, muted } from "@/components/win";

/** 키 회수 — 키 파일과 등록부에서 지운다. 떠 있는 연결도 다음 요청부터 키 없는 연결이 된다. */
export function Revoke({ id, name, onChanged }: { id: AgentId; name: string; onChanged: () => void }) {
  const [ask, setAsk] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const go = async () => {
    try {
      await withUnlock(() => invoke("revoke_agent_key", { id }));
      setAsk(false);
      onChanged();
    } catch (e) {
      setErr(String(e));
    }
  };
  return (
    <div className="mt-10">
      <Eyebrow className="mb-1">{t("AI 에이전트 키", "AI agent key")}</Eyebrow>
      {ask ? (
        <>
          <p className={cn("text-md leading-relaxed max-w-[640px]", inkSoft)}>
            {t(
              `${name}의 AI 에이전트 키를 지우시겠습니까? 에이전트 키가 없는 AI는 승인 하에만 결제할 수 있습니다. 회수 후 새 키를 만들 수 있습니다.`,
              `Delete ${name}'s AI agent key? An AI without an agent key can only pay with your approval. You can make a new key after revoking.`,
            )}
          </p>
          <div className="mt-3 flex items-center gap-2">
            <button type="button" onClick={() => void go()} className="h-9 px-4 rounded-full text-md font-semibold bg-[var(--color-danger)] text-[var(--color-danger-fg)] hover:opacity-90 transition-opacity">
              {t("키 회수", "Revoke key")}
            </button>
            <button type="button" onClick={() => setAsk(false)} className={cn("h-9 px-3 text-md", muted)}>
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
