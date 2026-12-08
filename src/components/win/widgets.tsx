import { useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useCopy } from "@/lib/useCopy";
import { Check, Copy, ExternalLink, Pencil, X } from "lucide-react";
import { cn } from "@/lib/cn";
import { shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { IconButton, ink, muted } from "./base";

/** 이름 고치기 — 평소엔 글자 + 연필, 누르면 그 자리에서 입력 칸. Enter 저장 · Esc 취소. 빈 값 저장 = 원래 이름으로. */
export function RenameField({
  value,
  placeholder,
  onSave,
  className,
  size = "lg",
}: {
  value: string;
  /** 빈 값으로 저장하면 돌아갈 이름(AI가 붙인 이름표). */
  placeholder: string;
  onSave: (next: string) => Promise<void>;
  className?: string;
  size?: "lg" | "sm";
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (editing) input.current?.select();
  }, [editing]);
  const text = size === "lg" ? "text-lg font-semibold leading-tight" : "text-md font-semibold";
  async function save() {
    if (busy) return;
    setBusy(true);
    setErr(null);
    try {
      await onSave(draft);
      setEditing(false);
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }
  if (!editing) {
    return (
      <div className={cn("group flex items-center gap-1.5 min-w-0", className)}>
        <span className={cn(size === "lg" ? "break-words min-w-0" : "truncate", text, ink)} title={value}>
          {value}
        </span>
        <button
          type="button"
          onClick={() => {
            setDraft(value);
            setEditing(true);
          }}
          title={t("이름 바꾸기", "Rename")}
          aria-label={t("이름 바꾸기", "Rename")}
          className={cn(
            "shrink-0 w-7 h-7 rounded-full grid place-items-center opacity-50 group-hover:opacity-100 focus-visible:opacity-100",
            "hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)] transition",
            muted,
          )}
        >
          <Pencil size={13} />
        </button>
      </div>
    );
  }
  return (
    <div className={cn("min-w-0", className)}>
      <div className="flex items-center gap-1.5">
        <input
          ref={input}
          value={draft}
          maxLength={40}
          placeholder={placeholder}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            // 한글 조합 중의 Enter 는 글자 확정이지 저장이 아니다.
            if (e.nativeEvent.isComposing || e.keyCode === 229) return;
            if (e.key === "Enter") void save();
            if (e.key === "Escape") {
              e.preventDefault();
              setEditing(false);
            }
          }}
          disabled={busy}
          aria-label={t("프로젝트 이름", "Project name")}
          className={cn(
            "min-w-0 flex-1 bg-transparent outline-none rounded-[8px] px-1.5 -mx-1.5",
            "shadow-[inset_0_0_0_1.5px_var(--color-ok)]",
            text,
            ink,
          )}
        />
        <IconButton label={t("저장", "Save")} onClick={() => void save()}>
          <Check size={15} />
        </IconButton>
        <IconButton label={t("취소", "Cancel")} onClick={() => setEditing(false)}>
          <X size={15} />
        </IconButton>
      </div>
      {err && <p className="mt-1 text-sm text-[var(--color-danger)]">{err}</p>}
    </div>
  );
}

// ── 홈에서 옮겨 온 것 — 게이지·흰 단추. 모든 페이지가 같은 걸 쓴다. ──

export function Gauge({
  title,
  total,
  value,
  fill,
  muted,
  warn,
  track = true,
}: {
  title: string;
  total: string;
  value: string;
  fill: number;
  muted?: boolean;
  warn?: boolean;
  /** 활성 게이지의 빈 트랙(회색 막대) 표시 여부. 기본값 true. */
  track?: boolean;
}) {
  const showTrack = fill > 0 || (!muted && !warn && track);
  return (
    <div className="min-w-0">
      <div className="flex justify-between text-sm text-[var(--color-ink-500)] mb-2">
        <span>{title}</span>
        <span className="num">{total}</span>
      </div>
      <div
        className={cn(
          "num text-lg font-semibold mb-2.5",
          warn
            ? "text-[var(--color-danger)] text-md"
            : muted
              ? "text-[var(--color-ink-300)]"
              : "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]",
        )}
      >
        {value}
      </div>
      <div
        role="progressbar"
        aria-label={title}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(fill * 100)}
        aria-valuetext={value}
        // 한도가 설정된 활성 게이지는 0%일 때도 연한 회색 트랙을 유지해 시각적 뼈대를 보존한다.
        className={cn("h-1 rounded-full overflow-hidden", showTrack && "bg-[var(--color-ivory-300)]/75 dark:bg-[var(--color-night-700)]")}
      >
        {fill > 0 && (
          <div
            className="h-full rounded-full bg-[var(--color-ok)] transition-[width] duration-[var(--duration-slow)] ease-[var(--ease-standard)]"
            // 채움 = 남은 몫(큰 숫자 «… 남음» 과 같은 방향). 조금만 남았어도 «남아 있다» 가 보이게 최소 6px.
            style={{ width: `${fill * 100}%`, minWidth: 6 }}
          />
        )}
      </div>
    </div>
  );
}

export function GhostButton({
  onClick,
  children,
  disabled,
  size = "md",
}: {
  onClick: () => void;
  children: React.ReactNode;
  disabled?: boolean;
  /** lg = 홈의 받기·보내기처럼 그 화면의 주 동작(폭 고정, 가운데 정렬). */
  size?: "md" | "lg";
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={cn(
        "disabled:opacity-50 disabled:pointer-events-none",
        "inline-flex items-center text-md font-semibold",
        size === "lg" ? "h-11 min-w-[132px] px-5 justify-center gap-2 rounded-full" : "h-9 px-4 gap-1.5 rounded-full",
        "bg-white text-[var(--color-ink-700)] shadow-[inset_0_0_0_1px_var(--color-ivory-300)] hover:text-[var(--color-ink-900)]",
        "dark:bg-[var(--color-night-800)] dark:text-[var(--color-night-ink-soft)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] dark:hover:text-[var(--color-night-ink)]",
        "transition-colors duration-[var(--duration-fast)]",
      )}
    >
      {children}
    </button>
  );
}

/** 주소·서명 한 줄 — 평소엔 축약(앞 4 · 뒤 4), 누르면 그 자리에서 전체로 펼친다. 옆에 복사, 있으면 탐색기.
 *  목록·제목 같은 좁은 자리는 축약이 맞지만, 전체를 확인하고 싶은 사람에게 길이 하나는 있어야 한다. */
export function Addr({
  value,
  explorer,
  className,
  size = "sm",
}: {
  value: string;
  explorer?: string;
  className?: string;
  size?: "sm" | "md";
}) {
  const [open, setOpen] = useState(false);
  const [copied, copy, copiedText] = useCopy();
  const short = shortenAddress(value);
  return (
    <span className={cn("inline-flex items-baseline gap-0.5 min-w-0 max-w-full leading-5", className)}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        title={open ? t("줄이기", "Shorten") : t("전체 보기", "Show full")}
        aria-expanded={open}
        className={cn(
          size === "md" ? "text-md" : "text-sm",
          "font-mono leading-5 text-left select-text rounded-md px-1 -mx-1 hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)]",
          open && "break-all",
        )}
      >
        {open ? value : short}
      </button>
      <IconButton label={t("복사", "Copy")} onClick={() => void copy(value)} className="w-6 h-6 -my-0.5 self-center">
        {copied && copiedText === value ? <Check size={13} className="text-[var(--color-ok)]" /> : <Copy size={13} />}
      </IconButton>
      {explorer && (
        <IconButton
          label={t("탐색기에서 보기", "View in explorer")}
          onClick={() => void openUrl(explorer).catch(() => {})}
          className="w-6 h-6 -my-0.5 self-center"
        >
          <ExternalLink size={13} />
        </IconButton>
      )}
    </span>
  );
}
