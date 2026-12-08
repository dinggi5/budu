// 이 AI 의 몫 — 위임장 보기·쓰기·끝내기.

import { useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Loader2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { useClearOnHidden } from "@/lib/privacy";
import type { AgentId, AgentView } from "@/lib/types";
import { PwInput, inputBase } from "@/components/ui";
import { Eyebrow, GhostButton, inkSoft, muted, faint } from "@/components/win";
import { Fact } from "../ledger/parts";
import { day, none } from "./bits";

/** 이 AI의 몫 — 위임장. 지갑 키로 서명하니 암호가 든다. */
export function Mandate({ id, view, onChanged }: { id: AgentId; view: AgentView | null; onChanged: () => void }) {
  const chain = useChain();
  const m = view?.mandate ?? null;
  const [editing, setEditing] = useState(false);
  const [ending, setEnding] = useState(false);
  const [budget, setBudget] = useState("");
  const [daily, setDaily] = useState("");
  const [sellers, setSellers] = useState("");
  const [days, setDays] = useState("30");
  const [pw, setPw] = useState("");
  useClearOnHidden(() => setPw(""));
  const [daysEdited, setDaysEdited] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const busyRef = useRef(false);
  // 편집을 열 때 검토한 체인·키·위임장 판본과 원래 만료 시각을 고정 — 기간을 안 고치면 기존 만료 시각을 유지한다.
  const reviewedRef = useRef<{ chainId: number; keyTail: string; mandateId: string | null; origExpiresAt: number | null } | null>(null);

  const open = () => {
    reviewedRef.current = {
      chainId: chain.id,
      keyTail: view?.key_tail ?? "",
      mandateId: m?.id ?? null,
      origExpiresAt: m && !m.expired ? m.expires_at : null,
    };
    setBudget(m && !none(m.budget) ? m.budget : "");
    setDaily(m && !none(m.daily) ? m.daily : "");
    setSellers(m ? m.sellers.join("\n") : "");
    // 기간은 지금 판의 남은 날로 — 고치기만 해도 «끝 없음» 이 30일로 바뀌면 안 된다.
    setDays(!m || m.expired ? "30" : m.expires_at === 0 ? "0" : String(Math.max(1, Math.ceil((m.expires_at - Date.now() / 1000) / 86400))));
    setDaysEdited(false);
    setPw("");
    setErr(null);
    setEnding(false);
    setEditing(true);
  };
  const close = () => {
    if (busyRef.current) return;
    reviewedRef.current = null;
    setEditing(false);
    setEnding(false);
    setPw("");
    setErr(null);
  };

  const sign = async () => {
    if (busyRef.current) return;
    if (!pw) {
      setErr(t("지갑 암호를 넣으십시오.", "Enter your wallet password."));
      return;
    }
    const rev = reviewedRef.current;
    if (
      rev &&
      (rev.chainId !== chain.id || rev.keyTail !== (view?.key_tail ?? "") || rev.mandateId !== (m?.id ?? null))
    ) {
      setPw("");
      setErr(
        t(
          "편집하는 사이 네트워크·에이전트 키 또는 기존 AI 예산이 바뀌었습니다. 취소 후 최신 상태를 확인하고 다시 진행해 주십시오.",
          "The network, agent key, or mandate changed while editing. Cancel, review the latest state, and try again.",
        ),
      );
      return;
    }
    const keepOrigExpiry = !ending && !daysEdited && rev?.origExpiresAt != null;
    const rawDays = days.trim();
    const d = keepOrigExpiry ? 0 : rawDays === "" ? Number.NaN : Number(rawDays);
    if (!ending && (!Number.isInteger(d) || d < 0)) {
      setErr(t("기간은 0 이상의 정수(일)로 입력하십시오. 0 = 끝 없음.", "Enter days as a whole number (0 = no end)."));
      return;
    }
    const pass = pw;
    busyRef.current = true;
    setBusy(true);
    setErr(null);
    setPw("");
    try {
      if (ending) {
        await invoke("end_mandate", { agent: id, password: pass });
      } else {
        const list = sellers
          .split(/[\s,]+/)
          .map((s) => s.trim())
          .filter(Boolean);
        await invoke("set_mandate", {
          agent: id,
          password: pass,
          budget,
          daily,
          sellers: list,
          expiresDays: d,
          preserveExpiresAt: keepOrigExpiry ? rev!.origExpiresAt : null,
        });
      }
      busyRef.current = false;
      setBusy(false);
      close();
      onChanged();
    } catch (e) {
      setErr(String(e));
      busyRef.current = false;
      setBusy(false);
    }
  };

  return (
    <>
      <Eyebrow className="mt-10 mb-1">{t("AI 예산", "Mandate")}</Eyebrow>
      {view?.mandate_error && <p className="mb-3 text-sm text-[var(--color-danger)] break-words">{t(`AI 예산 파일을 못 읽어 이 AI의 결제를 막고 있습니다 — ${view.mandate_error}`, `The mandate file can't be read, so this AI's payments are blocked — ${view.mandate_error}`)}</p>}
      {!view?.registered ? (
        <p className={cn("text-md leading-relaxed", muted)}>{t("먼저 AI를 연결하십시오. AI 예산은 AI 에이전트 키 안에 묶여 부여됩니다.", "Connect the AI first. The mandate is given bound to the AI's agent key.")}</p>
      ) : editing ? (
        <div className="max-w-[480px] space-y-4">
          {!ending && (
            <>
              <Field label={t("예산 (USDC, 비우면 없음)", "Budget (USDC, blank = none)")}>
                <input value={budget} onChange={(e) => setBudget(e.target.value)} inputMode="decimal" placeholder="1.00" className={cn(inputBase, "text-md num")} />
              </Field>
              <Field label={t("하루 한도 (USDC, 비우면 없음)", "Daily limit (USDC, blank = none)")}>
                <input value={daily} onChange={(e) => setDaily(e.target.value)} inputMode="decimal" placeholder="0.20" className={cn(inputBase, "text-md num")} />
              </Field>
              <Field label={t("허용 판매자 (받는 주소, 줄마다 하나 · 16곳까지 · 비우면 아무 판매자)", "Allowed sellers (pay-to address, one per line · up to 16 · blank = any)")}>
                <textarea value={sellers} onChange={(e) => setSellers(e.target.value)} rows={3} className={cn(inputBase, "h-auto py-2 text-sm font-mono")} />
              </Field>
              <Field label={t("기간 (일, 0 = 끝 없음)", "Period (days, 0 = no end)")}>
                <input value={days} onChange={(e) => { setDays(e.target.value); setDaysEdited(true); }} inputMode="numeric" className={cn(inputBase, "text-md num")} />
              </Field>
            </>
          )}
          {ending && (
            <p className={cn("text-md leading-relaxed", inkSoft)}>
              {t("AI 예산을 종료하면 이 AI는 AI 예산 없이 지갑 한도만 받습니다. 종료 기록도 서명해 남깁니다.", "Ending it leaves this AI with only the wallet limits. The end is signed and kept too.")}
            </p>
          )}
          <Field label={t("지갑 암호 — AI 예산에 지갑 키로 서명합니다", "Wallet password — signs the mandate with the wallet key")}>
            <PwInput value={pw} onChange={setPw} placeholder={t("암호", "Password")} onEnter={() => void sign()} autoFocus />
          </Field>
          {err && <p className="text-sm text-[var(--color-danger)] break-words">{err}</p>}
          <div className="flex items-center gap-2">
            <GhostButton onClick={() => void sign()} disabled={busy}>
              {busy ? <Loader2 size={13} className="animate-spin" /> : null}
              {ending ? t("종료 서명", "Sign the end") : t("AI 예산 서명", "Sign mandate")}
            </GhostButton>
            <button type="button" onClick={close} disabled={busy} className={cn("h-9 px-3 text-md disabled:opacity-40", muted)}>
              {t("취소", "Cancel")}
            </button>
          </div>
        </div>
      ) : m ? (
        <>
          <div className="grid grid-cols-2 min-[900px]:grid-cols-4 gap-6">
            <Fact title={t("예산", "Budget")} value={none(m.budget) ? t("없음", "None") : `${m.used} / ${m.budget}`} />
            <Fact title={t("오늘", "Today")} value={none(m.daily) ? t("없음", "None") : `${m.used_today} / ${m.daily}`} />
            <Fact title={t("판매자", "Sellers")} value={m.sellers.length === 0 ? t("아무나", "Any") : t(`${m.sellers.length}곳`, `${m.sellers.length}`)} />
            <Fact title={t("기간", "Until")} value={m.expires_at === 0 ? t("끝 없음", "No end") : day(m.expires_at)} />
          </div>
          {m.stale && (
            <p className="mt-3 text-sm text-[var(--color-danger)]">
              {t("다시 등록해 키가 바뀌었습니다. 이 AI 예산은 예전 키에 묶여 있어 이 AI의 결제를 모두 막고 있습니다 — «수정» 으로 다시 서명하십시오.", "The key changed when you re-registered. This mandate is bound to the old key, so every payment from this AI is blocked — use Edit to re-sign it.")}
            </p>
          )}
          {!m.usage_ok && (
            <p className="mt-3 text-sm text-[var(--color-danger)]">
              {m.usage_archive
                ? t(
                    `보관 파일(${m.usage_archive})에 손상된 줄이 있어 사용액을 확정할 수 없습니다. 원본을 보존한 채 영수증·서명 기록으로 확인해 복구하기 전까지 이 AI의 결제를 막습니다.`,
                    `The history archive (${m.usage_archive}) has a damaged line so spending can't be verified. Keep the original file and restore from verified receipts — until then this AI's payments are blocked.`,
                  )
                : t("내역을 못 읽어 사용액을 셀 수 없어 이 AI의 결제를 막고 있습니다. 영수증·서명 기록을 확인한 뒤 AI 예산을 끝내고 새로 주면 다시 셉니다.", "The history can't be read, so spending can't be counted and this AI's payments are blocked. Check your receipts, then end the mandate and give a new one to start over.")}
            </p>
          )}
          {m.expired && <p className="mt-3 text-sm text-[var(--color-danger)]">{t("기간이 끝났습니다 — 이 AI의 결제는 지금 모두 막힙니다.", "It has expired — every payment from this AI is blocked now.")}</p>}
          {m.sellers.length > 0 && (
            <ul className="mt-4">
              {m.sellers.map((s) => (
                <li key={s} className={cn("font-mono text-sm break-all py-1", muted)}>
                  {s}
                </li>
              ))}
            </ul>
          )}
          <p className={cn("mt-4 text-sm", faint)}>
            {t(`${m.id} · ${day(m.issued_at)} 서명`, `${m.id} · signed ${day(m.issued_at)}`)}
          </p>
          <div className="mt-4 flex items-center gap-2">
            <GhostButton onClick={open}>{t("수정", "Edit")}</GhostButton>
            <GhostButton
              onClick={() => {
                open();
                setEnding(true);
              }}
            >
              {t("종료", "End")}
            </GhostButton>
          </div>
        </>
      ) : (
        <>
          <p className={cn("text-md leading-relaxed max-w-[640px]", muted)}>
            {t(
              "AI 예산이 없습니다. 필요에 따라 예산을 설정하십시오.",
              "No mandate. Set a budget if you need one.",
            )}
          </p>
          <div className="mt-4">
            <GhostButton onClick={open}>{t("AI 예산 주기", "Give a mandate")}</GhostButton>
          </div>
        </>
      )}
    </>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="block">
      <span className={cn("block mb-1.5 text-sm", muted)}>{label}</span>
      {children}
    </label>
  );
}
