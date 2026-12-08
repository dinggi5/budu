// 프로젝트 무역 참조 정보 표시 및 인라인 편집(선박명 · 항차 · B/L 번호 · 프로젝트 코드).

import { useEffect, useState } from "react";
import { Ship } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { saveJobMeta, type JobTradeMeta } from "@/lib/jobMeta";
import { inputBase, primaryBtn, secondaryBtn } from "@/components/ui";
import { Tag, ink, muted, sunken } from "@/components/win";

export function TradeMetaBar({ job, meta }: { job: string; meta: JobTradeMeta }) {
  const chain = useChain();
  const [editing, setEditing] = useState(false);
  const [vessel, setVessel] = useState(meta.vessel);
  const [voyage, setVoyage] = useState(meta.voyage);
  const [blNo, setBlNo] = useState(meta.bl_no);
  const [projectCode, setProjectCode] = useState(meta.project_code);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  function resetDraft() {
    setVessel(meta.vessel);
    setVoyage(meta.voyage);
    setBlNo(meta.bl_no);
    setProjectCode(meta.project_code);
    setErr(null);
  }

  useEffect(() => {
    resetDraft();
    setEditing(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [job, meta.vessel, meta.voyage, meta.bl_no, meta.project_code]);

  const hasAny = Boolean(meta.vessel || meta.voyage || meta.bl_no || meta.project_code);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setErr(null);
    try {
      await saveJobMeta(
        job,
        { vessel: vessel.trim(), voyage: voyage.trim(), bl_no: blNo.trim(), project_code: projectCode.trim() },
        chain.id,
      );
      setEditing(false);
    } catch (error) {
      setErr(String(error));
    } finally {
      setBusy(false);
    }
  }

  if (!editing) {
    return (
      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        {meta.vessel && (
          <Tag tone="idle">
            <Ship size={11} />
            {meta.vessel}
          </Tag>
        )}
        {meta.voyage && <Tag tone="idle">{t(`항차 ${meta.voyage}`, `Voyage ${meta.voyage}`)}</Tag>}
        {meta.bl_no && <Tag tone="idle">B/L {meta.bl_no}</Tag>}
        {meta.project_code && <Tag tone="idle">{meta.project_code}</Tag>}
        <button
          type="button"
          onClick={() => {
            resetDraft();
            setEditing(true);
          }}
          className={cn("text-sm hover:underline px-1.5 py-0.5 rounded-md", muted)}
        >
          {hasAny ? t("무역 정보 수정", "Edit trade refs") : t("+ 선박·항차·B/L 태그 추가", "+ Add vessel / voyage / B/L tags")}
        </button>
      </div>
    );
  }

  return (
    <form onSubmit={(e) => void submit(e)} className={cn("mt-4 rounded-[var(--radius-card)] p-4", sunken)}>
      <div className={cn("text-sm font-semibold mb-2.5", ink)}>
        {t("무역 참조 정보 (선택 입력 · 정산서·ERP 전표에 반영)", "Trade references (optional · included in statements & ERP exports)")}
      </div>
      <div className="grid grid-cols-1 min-[520px]:grid-cols-2 gap-2.5">
        <label className="block">
          <span className={cn("block text-sm mb-1", muted)}>{t("선박명", "Vessel name")}</span>
          <input
            value={vessel}
            onChange={(e) => setVessel(e.target.value)}
            maxLength={60}
            placeholder={t("예: HMM 가온호", "e.g. HMM GAON")}
            className={cn(inputBase, "h-9 text-sm")}
          />
        </label>
        <label className="block">
          <span className={cn("block text-sm mb-1", muted)}>{t("항차 (Voyage)", "Voyage")}</span>
          <input
            value={voyage}
            onChange={(e) => setVoyage(e.target.value)}
            maxLength={32}
            placeholder={t("예: 014E", "e.g. 014E")}
            className={cn(inputBase, "h-9 text-sm")}
          />
        </label>
        <label className="block">
          <span className={cn("block text-sm mb-1", muted)}>{t("B/L 번호", "B/L number")}</span>
          <input
            value={blNo}
            onChange={(e) => setBlNo(e.target.value)}
            maxLength={48}
            placeholder="HDMU20261208001"
            spellCheck={false}
            className={cn(inputBase, "h-9 text-sm font-mono")}
          />
        </label>
        <label className="block">
          <span className={cn("block text-sm mb-1", muted)}>{t("프로젝트 코드", "Project code")}</span>
          <input
            value={projectCode}
            onChange={(e) => setProjectCode(e.target.value)}
            maxLength={48}
            placeholder="PUS-2026-041"
            spellCheck={false}
            className={cn(inputBase, "h-9 text-sm font-mono")}
          />
        </label>
      </div>
      {err && <p className="mt-2 text-sm text-[var(--color-danger)]">{err}</p>}
      <div className="mt-3 flex items-center justify-end gap-2">
        <button
          type="button"
          onClick={() => {
            resetDraft();
            setEditing(false);
          }}
          disabled={busy}
          className={cn(secondaryBtn, "h-8 px-3.5 text-sm")}
        >
          {t("취소", "Cancel")}
        </button>
        <button type="submit" disabled={busy} className={cn(primaryBtn, "w-auto h-8 px-4 text-sm font-semibold")}>
          {busy ? t("저장 중…", "Saving…") : t("저장", "Save")}
        </button>
      </div>
    </form>
  );
}
