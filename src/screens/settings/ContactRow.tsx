// 거래처 주소록의 조각 — 주소 한 줄(별칭·주소·자동 승인 스위치·고치기·지우기)과 회사 묶음 머리줄.

import { useState, type KeyboardEvent, type ReactNode } from "react";
import { ChevronDown, Pencil, Trash2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { shortenAddress } from "@/lib/format";
import { inputBase, Switch } from "@/components/ui";
import { Addr } from "@/components/win";
import { t } from "@/lib/i18n";
import type { Contact } from "@/lib/useContacts";

/** 이름표 길이 — 백엔드(`contacts/mod.rs` LABEL_MAX_CHARS)와 같다. */
export const LABEL_MAX = 40;
export const labelInput = cn(inputBase, "min-w-0 text-sm");
const iconBtn = "shrink-0 p-1 rounded-md text-[var(--color-ink-300)] transition-colors disabled:opacity-50";
const quiet = "text-[var(--color-ink-300)] hover:underline disabled:opacity-50";

/** 줄 아래에 펼쳐지는 확인·고치기 칸의 단추 두 개(취소 / 실행). */
function Actions({
  busy,
  onCancel,
  onOk,
  ok,
  tone = "ink",
}: {
  busy: boolean;
  onCancel: () => void;
  onOk: () => void;
  ok: string;
  tone?: "ink" | "ok" | "danger";
}) {
  return (
    <div className="mt-1.5 flex justify-end gap-3 text-sm">
      <button type="button" disabled={busy} onClick={onCancel} className={quiet}>
        {t("취소", "Cancel")}
      </button>
      <button
        type="button"
        disabled={busy}
        onClick={onOk}
        className={cn(
          "font-semibold hover:underline disabled:opacity-50",
          tone === "ok" && "text-[var(--color-ok)]",
          tone === "danger" && "text-[var(--color-danger)]",
          tone === "ink" && "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)]",
        )}
      >
        {ok}
      </button>
    </div>
  );
}

/** 입력 칸에서 Enter = 실행, Esc = 취소. 한글 조합 중의 Enter(글자 확정)는 넘긴다. */
export function keys(onOk: () => void, onCancel?: () => void) {
  return (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    if (e.key === "Enter") {
      e.preventDefault();
      onOk();
    } else if (e.key === "Escape" && onCancel) {
      e.preventDefault();
      onCancel();
    }
  };
}

type Mode = "view" | "edit" | "auto" | "remove";

export function ContactRow({
  c,
  companyListId,
  onSave,
  onAuto,
  onRemove,
}: {
  c: Contact;
  /** 회사 입력 칸의 자동 완성 목록(`<datalist>`) id. */
  companyListId: string;
  onSave: (name: string, company: string) => Promise<string | null>;
  onAuto: (on: boolean) => Promise<string | null>;
  onRemove: () => Promise<string | null>;
}) {
  const [mode, setMode] = useState<Mode>("view");
  const [name, setName] = useState(c.name);
  const [company, setCompany] = useState(c.company);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const who = c.name || shortenAddress(c.addr);

  async function run(fn: () => Promise<string | null>) {
    if (busy) return;
    setBusy(true);
    setErr(null);
    const e = await fn();
    setBusy(false);
    setErr(e);
    if (!e) setMode("view");
  }

  function show(next: Mode) {
    if (busy) return;
    setErr(null);
    if (next === "edit") {
      setName(c.name);
      setCompany(c.company);
    }
    setMode((m) => (m === next ? "view" : next));
  }

  const cancel = () => show("view");
  const save = () => void run(() => onSave(name, company));

  return (
    <li className="rounded-lg px-2 py-1.5">
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0">
          {c.name && <p className="text-md truncate">{c.name}</p>}
          <Addr value={c.addr} className="text-[var(--color-ink-500)]" />
        </div>
        <div className="flex items-center gap-1.5 shrink-0">
          <span className="hidden win:inline text-sm text-[var(--color-ink-300)]">{t("자동 승인", "Auto-approve")}</span>
          {/* 켜기는 주소 전체를 보여 주고 한 번 더 묻는다 — 별칭만 보고 켜지 않게. 끄기는 바로. */}
          <Switch
            checked={c.auto}
            onToggle={() => (c.auto ? void run(() => onAuto(false)) : show("auto"))}
            label={t(`${who} 자동 승인`, `Auto-approve ${who}`)}
          />
          <button
            type="button"
            disabled={busy}
            onClick={() => show("edit")}
            aria-label={t(`${who} 수정`, `Edit ${who}`)}
            className={cn(iconBtn, "hover:text-[var(--color-ink-700)]")}
          >
            <Pencil size={13} />
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => show("remove")}
            aria-label={t(`${who} 삭제`, `Delete ${who}`)}
            className={cn(iconBtn, "hover:text-[var(--color-danger)]")}
          >
            <Trash2 size={13} />
          </button>
        </div>
      </div>
      {mode === "edit" && (
        <div className="mt-2">
          <div className="grid grid-cols-2 gap-2">
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={keys(save, cancel)}
              placeholder={t("별칭", "Label")}
              aria-label={t("별칭", "Label")}
              maxLength={LABEL_MAX}
              autoFocus
              className={labelInput}
            />
            <input
              value={company}
              onChange={(e) => setCompany(e.target.value)}
              onKeyDown={keys(save, cancel)}
              list={companyListId}
              placeholder={t("회사", "Company")}
              aria-label={t("회사", "Company")}
              maxLength={LABEL_MAX}
              className={labelInput}
            />
          </div>
          <Actions busy={busy} onCancel={cancel} onOk={save} ok={t("저장", "Save")} />
        </div>
      )}
      {mode === "auto" && (
        <div className="mt-2 text-sm">
          <p className="text-[var(--color-ink-500)]">
            {t(
              "자동 승인을 켜면 이 주소로의 자율 결제가 비밀번호 없이 승인됩니다. 별칭이 아니라 아래 주소를 끝까지 확인해 주십시오.",
              "With auto-approve on, autopay to this address is approved without your password. Check the full address below, not just the label.",
            )}
          </p>
          {/* 네 글자씩 끊어 보여 준다 — 가운데 글자까지 견주기 쉽게. 복사는 줄 위 주소의 복사 단추로. */}
          <p className="mt-1 font-mono select-text">
            {(c.addr.match(/.{1,4}/g) ?? [c.addr]).map((part, i) => (
              <span key={i} className="inline-block mr-1.5">
                {part}
              </span>
            ))}
          </p>
          <Actions busy={busy} onCancel={cancel} onOk={() => void run(() => onAuto(true))} ok={t("자동 승인 켜기", "Turn on")} tone="ok" />
        </div>
      )}
      {mode === "remove" && (
        <div className="mt-2 text-sm">
          <p className="text-[var(--color-ink-500)]">
            {c.auto
              ? t("주소록에서 삭제하고 자동 승인도 해제합니다.", "Deletes this address and turns off its auto-approve.")
              : t("주소록에서 삭제합니다.", "Deletes this address from the address book.")}
          </p>
          <Actions busy={busy} onCancel={cancel} onOk={() => void run(onRemove)} ok={t("삭제", "Delete")} tone="danger" />
        </div>
      )}
      {err && <p className="mt-1.5 text-sm text-[var(--color-danger)] break-all">{err}</p>}
    </li>
  );
}

/** 회사 묶음의 머리줄 — 누르면 접고 펼친다. 이름이 있는 회사는 이름을 바꿀 수 있다(그 회사의 주소가 모두 따라간다). */
export function CompanyHeader({
  company,
  count,
  open,
  onToggle,
  onRename,
  children,
}: {
  /** 빈 문자열 = 회사를 정하지 않은 주소들. */
  company: string;
  count: number;
  open: boolean;
  onToggle: () => void;
  onRename: (to: string) => Promise<string | null>;
  children?: ReactNode;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(company);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const label = company || t("회사 미지정", "No company");

  async function rename() {
    if (busy) return;
    setBusy(true);
    const e = await onRename(draft);
    setBusy(false);
    setErr(e);
    if (!e) setEditing(false);
  }
  const cancel = () => {
    setEditing(false);
    setErr(null);
  };

  return (
    <li className="mt-2 first:mt-0">
      <div className="flex items-center justify-between gap-2 px-2 py-1">
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={open}
          className="flex items-center gap-1 min-w-0 text-sm text-[var(--color-ink-500)]"
        >
          <ChevronDown size={12} className={cn("shrink-0 transition-transform duration-[var(--duration-base)]", !open && "-rotate-90")} />
          <span className="truncate font-semibold">{label}</span>
          <span className="shrink-0 text-[var(--color-ink-300)]">{count}</span>
        </button>
        {company && (
          <button
            type="button"
            onClick={() => {
              setDraft(company);
              setErr(null);
              setEditing((v) => !v);
            }}
            aria-label={t(`${company} 이름 바꾸기`, `Rename ${company}`)}
            className={cn(iconBtn, "hover:text-[var(--color-ink-700)]")}
          >
            <Pencil size={12} />
          </button>
        )}
      </div>
      {editing && (
        <div className="px-2 pb-1">
          <input
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={keys(() => void rename(), cancel)}
            placeholder={t("회사 (비우면 미지정)", "Company (leave empty for none)")}
            aria-label={t("회사 이름", "Company name")}
            maxLength={LABEL_MAX}
            autoFocus
            className={labelInput}
          />
          <Actions busy={busy} onCancel={cancel} onOk={() => void rename()} ok={t("저장", "Save")} />
          {err && <p className="mt-1.5 text-sm text-[var(--color-danger)] break-all">{err}</p>}
        </div>
      )}
      {open && children}
    </li>
  );
}
