// 외부 파트너 JSON 메타데이터 가져오기 모달 — 파일 선택 또는 JSON 붙여넣기.

import { useEffect, useRef, useState } from "react";
import { Check, Copy, Upload } from "lucide-react";
import { PARTNER_JSON_TEMPLATE } from "@/data/directory";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { CloseButton, modalCard, modalOverlay, primaryBtn, secondaryBtn } from "@/components/ui";
import { ink, muted } from "@/components/win";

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
  const [raw, setRaw] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [copied, copy] = useCopy();
  const dialogRef = useRef<HTMLDivElement>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  useFocusTrap(dialogRef, open && !suspended);

  useEffect(() => {
    if (!open || suspended) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) {
        e.preventDefault();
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
    try {
      setRaw(await file.text());
      setErr(null);
    } catch {
      setErr(t("파일을 읽지 못했습니다.", "Couldn't read the file."));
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
      setRaw("");
      onClose();
    }
  }

  return (
    <div className={modalOverlay} onMouseDown={(e) => e.target === e.currentTarget && !busy && onClose()}>
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label={t("외부 데이터 공급사 추가", "Add external data provider")}
        className={cn(modalCard, "max-w-lg p-6")}
      >
        <CloseButton onClose={() => !busy && onClose()} />
        <h2 className={cn("text-lg font-semibold pr-8", ink)}>
          {t("외부 데이터 공급사 추가", "Add external data provider")}
        </h2>
        <p className={cn("mt-1.5 text-sm leading-relaxed", muted)}>
          {t(
            "해외 항만·민간 선박 위치·운임·탄소 데이터 공급사 파일을 불러오거나 양식을 붙여 넣어 목록에 추가합니다. 앱은 외부 서버로 자동 연결하지 않습니다.",
            "Load a provider file or paste a provider format to add external port, vessel tracking, freight, or carbon data sources locally. Budu never fetches third-party catalogs automatically.",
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
          onChange={(e) => setRaw(e.target.value)}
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
          <button type="button" onClick={onClose} disabled={busy} className={cn(secondaryBtn, "px-4")}>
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
