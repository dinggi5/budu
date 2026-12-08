// 외부 파트너 JSON 메타데이터 가져오기 모달 — 파일 선택 또는 JSON 붙여넣기.

import { useEffect, useRef, useState } from "react";
import { Check, Copy, Upload } from "lucide-react";
import { PARTNER_JSON_TEMPLATE } from "@/data/directory";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { HelpTip } from "@/components/HelpTip";
import { CloseButton, modalCard, modalOverlay, primaryBtn, secondaryBtn } from "@/components/ui";
import { ink, muted } from "@/components/win";

/** 도움말 화면으로 잠시 이동했다 돌아와도 작성 중이던 JSON 초안이 날아가지 않도록 유지한다(닫기·추가 완료 시 비움). */
let savedImportDraft = "";

export function DirectoryImportSheet({
  open,
  suspended,
  onClose,
  onImport,
}: {
  open: boolean;
  suspended?: boolean;
  onClose: () => void;
  onImport: (rawJson: string) => Promise<string | null>;
}) {
  const [raw, setRaw] = useState(() => savedImportDraft);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [copied, copy] = useCopy();
  const dialogRef = useRef<HTMLDivElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const fileSeq = useRef(0);

  const updateRaw = (next: string) => {
    savedImportDraft = next;
    setRaw(next);
  };

  const handleClose = () => {
    if (busy) return;
    fileSeq.current += 1;
    savedImportDraft = "";
    setRaw("");
    setErr(null);
    onClose();
  };

  useFocusTrap(dialogRef, open && !suspended);

  useEffect(() => {
    if (!open || suspended) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) {
        e.preventDefault();
        fileSeq.current += 1;
        savedImportDraft = "";
        setRaw("");
        setErr(null);
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, suspended, busy, onClose]);

  if (!open) return null;

  async function handleFile(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (file.size > 256 * 1024) {
      setErr(t("파일 크기가 256 KB 를 넘습니다.", "File exceeds 256 KB."));
      return;
    }
    const seq = ++fileSeq.current;
    try {
      const text = await file.text();
      if (fileSeq.current !== seq) return;
      updateRaw(text);
      setErr(null);
    } catch {
      if (fileSeq.current === seq) setErr(t("파일을 읽지 못했습니다.", "Couldn't read the file."));
    }
  }

  async function submit() {
    if (!raw.trim() || busy) return;
    setBusy(true);
    setErr(null);
    const e = await onImport(raw);
    setBusy(false);
    if (e) {
      setErr(e);
    } else {
      updateRaw("");
      onClose();
    }
  }

  return (
    <div className={modalOverlay} onMouseDown={(e) => e.target === e.currentTarget && !busy && handleClose()}>
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label={t("외부 데이터 공급사 추가", "Add external data provider")}
        className={cn(modalCard, "max-w-lg p-6")}
      >
        <CloseButton onClose={handleClose} />
        <div className="flex items-center gap-1.5 pr-8">
          <h2 className={cn("text-lg font-semibold", ink)}>
            {t("외부 데이터 공급사 추가", "Add external data provider")}
          </h2>
          {!busy && (
            <HelpTip label={t("외부 데이터 공급사 추가", "Add external data provider")} topic="directory" align="center">
              <p>
                {t(
                  "데이터 공급사가 제공한 등록 파일(JSON)을 불러오거나, 아래 «양식 예시 복사»를 참고해 직접 작성해 넣을 수 있습니다.",
                  "Load a JSON registration file from a data provider, or copy the sample format below to fill one in yourself.",
                )}
              </p>
              <p>
                {t(
                  "필수 항목: 공급사 고유 ID(이미 추가한 외부 공급사와 같은 ID는 덮어쓰며, 기본 내장 ID나 파일 안 중복 ID는 불가), 공급사 이름·항만 정보, 받는 솔라나 주소, 데이터 서버 주소(URL), 제공 항목과 단가.",
                  "Required fields: unique provider ID (reusing an existing custom ID updates it; built-in IDs and duplicates within one file are rejected), provider & port info, payout Solana address, server URL, and offered endpoints with prices.",
                )}
              </p>
              <p>
                {t(
                  "로컬 등록 자체는 무료이며, 목록에 추가만 해서는 외부 서버로 자동 연결되거나 결제가 일어나지 않습니다.",
                  "Local registration is free; adding an entry never connects to external servers or triggers payments automatically.",
                )}
              </p>
            </HelpTip>
          )}
        </div>
        <p className={cn("mt-1.5 text-sm leading-relaxed", muted)}>
          {t(
            "외부 데이터 공급사의 등록 파일(JSON)을 불러오거나 아래에 붙여 넣어 내 목록에 추가합니다.",
            "Load a provider registration file (JSON) or paste it below to add an external data source to your list.",
          )}
        </p>

        <div className="mt-4 flex flex-wrap items-center gap-2">
          <input ref={fileRef} type="file" accept=".json,application/json" onChange={handleFile} className="hidden" />
          <button type="button" onClick={() => fileRef.current?.click()} className={cn(secondaryBtn, "h-8 px-3 text-sm")}>
            <Upload size={13} />
            {t("공급사 파일 불러오기", "Load provider file")}
          </button>
          <button type="button" onClick={() => copy(PARTNER_JSON_TEMPLATE)} className={cn(secondaryBtn, "h-8 px-3 text-sm")}>
            {copied ? <Check size={13} className="text-[var(--color-ok)]" /> : <Copy size={13} />}
            {copied ? t("양식 복사됨", "Sample copied") : t("양식 예시 복사", "Copy sample format")}
          </button>
        </div>

        <textarea
          value={raw}
          onChange={(e) => updateRaw(e.target.value)}
          rows={9}
          spellCheck={false}
          placeholder={PARTNER_JSON_TEMPLATE}
          aria-label={t("외부 데이터 공급사 등록 양식", "External data provider format")}
          className={cn(
            "mt-3 w-full rounded-[var(--radius-card)] p-3 font-mono text-sm outline-none resize-y",
            "bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]",
            "border border-[var(--color-ivory-400)] dark:border-[var(--color-night-700)] focus:border-[var(--color-ok)]",
            ink,
          )}
        />

        {err && <p className="mt-2 text-sm text-[var(--color-danger)] break-words">{err}</p>}

        <div className="mt-4 flex items-center justify-end gap-2">
          <button type="button" onClick={handleClose} disabled={busy} className={cn(secondaryBtn, "px-4")}>
            {t("취소", "Cancel")}
          </button>
          <button type="button" onClick={() => void submit()} disabled={busy || !raw.trim()} className={cn(primaryBtn, "w-auto px-5")}>
            {busy ? t("확인 중…", "Checking…") : t("목록에 추가", "Add to list")}
          </button>
        </div>
      </div>
    </div>
  );
}
