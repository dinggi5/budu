// 큰 창 공용 조각 — 홈 기준으로 통일, 창을 꽉 채운다.
//
// 문법 하나로 모든 페이지를 그린다:
//   - 고른 항목은 선이 아니라 **회색 둥근 면**(`Selectable`). 목록 사이 구분선은 아주 옅게, 묶음 머리엔 선을 긋지 않는다.
//   - 상태는 작은 색 꼬리표(`Tag`) — 초록(나감)·빨강(문제)·회색(대기·안 나감). 보라는 돈이 걸린 곳(게이지·열린 작업)에만.
//   - 도구는 둥근 아이콘 단추(`IconButton`).
//   - 열 폭에 상한을 두지 않는다 — 넓어지면 목록·상세 단이 늘어난다(기본 960×720 의 모습은 그대로).

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Copy, ExternalLink, Pencil, X } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import type { Tone } from "@/lib/ledger";

/** 요소의 실제 폭 — 창 폭이 아니라 레일·오른쪽 패널을 뺀 자리로 단을 접고 편다(패널을 열면 창 폭 기준이 거짓이 된다). */
export function useWidth<T extends HTMLElement>(): [(el: T | null) => void, number] {
  // 콜백 ref — 이른 return 으로 요소가 나중에 생기거나 바뀌어도 다시 잰다. 그리기 전에 재서 첫 프레임이 튀지 않게.
  const [el, setEl] = useState<T | null>(null);
  const [w, setW] = useState(() => window.innerWidth);
  useLayoutEffect(() => {
    if (!el) return;
    setW(el.getBoundingClientRect().width);
    const ro = new ResizeObserver(([e]) => setW(e.contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, [el]);
  return [setEl, w];
}

/** 브라우저 저장소에 든 작은 화면 선호(단 접기 등). 못 읽으면 기본값 — 화면 모양일 뿐 돈과 무관하다. */
export function usePref<T extends string>(key: string, fallback: T): [T, (v: T) => void] {
  const [v, setV] = useState<T>(() => {
    try {
      return (localStorage.getItem(`budu.${key}`) as T | null) ?? fallback;
    } catch {
      return fallback;
    }
  });
  const save = (next: T) => {
    setV(next);
    try {
      localStorage.setItem(`budu.${key}`, next);
    } catch {
      /* 저장 못 해도 이번 화면에선 적용된다 */
    }
  };
  return [v, save];
}

export const ink = "text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]";
export const inkSoft = "text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]";
export const muted = "text-[var(--color-ink-500)]";
export const faint = "text-[var(--color-ink-300)]";
/** 가라앉은 판(왼쪽 목록 단·오른쪽 패널) — 홈의 일지 판과 같은 색. */
export const sunken = "bg-[var(--color-ivory-200)]/60 dark:bg-[var(--color-night-800)]";
/** 아주 옅은 목록 구분선. */
export const hairline = "border-[var(--color-ivory-200)] dark:border-[var(--color-night-700)]/70";

/** 페이지 제목 — 24px 굵게 + 한 줄 설명. 홈의 잔액 눈썹과 같은 왼쪽 선에 선다. */
export function PageTitle({ title, sub, aside }: { title: React.ReactNode; sub?: React.ReactNode; aside?: React.ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-4">
      <div className="min-w-0">
        <h1 className={cn("text-lg leading-tight font-semibold", ink)}>{title}</h1>
        {sub && <p className={cn("mt-1.5 text-md leading-relaxed", muted)}>{sub}</p>}
      </div>
      {aside && <div className="shrink-0 flex items-center gap-1.5">{aside}</div>}
    </div>
  );
}

/** 작은 묶음 이름 — 선 없이 글자 위계로만(12px, 회색). */
export function Eyebrow({ children, className }: { children: React.ReactNode; className?: string }) {
  return <div className={cn("text-sm font-semibold", muted, className)}>{children}</div>;
}

/** 고를 수 있는 줄 — 고르면 회색 둥근 면. */
export function Selectable({
  on,
  onClick,
  className,
  children,
  label,
}: {
  on: boolean;
  onClick: () => void;
  className?: string;
  children: React.ReactNode;
  label?: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={on}
      aria-label={label}
      className={cn(
        "w-full text-left rounded-[10px] transition-colors duration-[var(--duration-fast)]",
        on
          ? "bg-[var(--color-ivory-300)]/70 dark:bg-[var(--color-night-600)]"
          : "hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)]/60",
        className,
      )}
    >
      {children}
    </button>
  );
}

/** 상태 꼬리표 — Ulysses 의 «초고·퇴고» 같은 작은 색 표. */
export function Tag({ tone, children, className }: { tone: Tone | "accent"; children: React.ReactNode; className?: string }) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 h-5 px-2.5 rounded-full text-sm font-semibold whitespace-nowrap",
        tone === "ok" && "text-[var(--color-ok)] bg-[var(--color-ok-tint)]",
        tone === "bad" && "text-[var(--color-danger)] bg-[var(--color-danger-tint)]",
        tone === "idle" && "text-[var(--color-ink-500)] bg-[var(--color-ivory-300)]/60 dark:bg-[var(--color-night-600)] dark:text-[var(--color-night-ink-soft)]",
        tone === "accent" && "text-[var(--color-ok)] bg-[var(--color-ok-tint)] dark:bg-[var(--color-ok)]/15",
        className,
      )}
    >
      {children}
    </span>
  );
}

/** 둥근 아이콘 단추. */
export function IconButton({
  label,
  onClick,
  on,
  disabled,
  children,
}: {
  label: string;
  onClick: () => void;
  on?: boolean;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={label}
      aria-label={label}
      aria-pressed={on}
      className={cn(
        "w-8 h-8 shrink-0 rounded-full grid place-items-center transition-colors duration-[var(--duration-fast)]",
        "disabled:opacity-40 disabled:pointer-events-none",
        on
          ? "bg-[var(--color-ivory-300)]/70 text-[var(--color-ink-900)] dark:bg-[var(--color-night-600)] dark:text-[var(--color-night-ink)]"
          : "text-[var(--color-ink-500)] hover:bg-[var(--color-ivory-200)] hover:text-[var(--color-ink-900)] dark:hover:bg-[var(--color-night-700)] dark:hover:text-[var(--color-night-ink)]",
      )}
    >
      {children}
    </button>
  );
}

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

/** 사실 한 줄 — 상세 단의 «이름 / 값». */
export function FactRow({ name, children }: { name: string; children: React.ReactNode }) {
  return (
    <div className="py-2">
      <dt className={cn("text-sm", muted)}>{name}</dt>
      <dd className={cn("mt-0.5 text-md break-words", ink)}>{children}</dd>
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

/** 주소·서명 한 줄 — 평소엔 축약(앞 6 · 뒤 4), 누르면 그 자리에서 전체로 펼친다. 옆에 복사, 있으면 탐색기.
 *  목록·제목 같은 좁은 자리는 축약이 맞지만, 전체를 확인하고 싶은 사람에게 길이 하나는 있어야 한다. */
export function Addr({ value, explorer, className }: { value: string; explorer?: string; className?: string }) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  const short = value.length < 12 ? value : `${value.slice(0, 6)}…${value.slice(-4)}`;
  const copy = () => {
    navigator.clipboard
      ?.writeText(value)
      .then(() => {
        setCopied(true);
        setTimeout(() => setCopied(false), 1400);
      })
      .catch(() => {});
  };
  return (
    <span className={cn("inline-flex items-center gap-0.5 min-w-0 max-w-full align-middle", className)}>
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        title={open ? t("줄이기", "Shorten") : t("전체 보기", "Show full")}
        aria-expanded={open}
        className={cn("font-mono text-sm text-left select-text rounded-md px-1 -mx-1 hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)]", open && "break-all")}
      >
        {open ? value : short}
      </button>
      <IconButton label={t("복사", "Copy")} onClick={copy}>
        {copied ? <Check size={13} className="text-[var(--color-ok)]" /> : <Copy size={13} />}
      </IconButton>
      {explorer && (
        <IconButton label={t("탐색기에서 보기", "View in explorer")} onClick={() => void openUrl(explorer).catch(() => {})}>
          <ExternalLink size={13} />
        </IconButton>
      )}
    </span>
  );
}

/** 큰 창 하위 화면의 2단 틀 — 왼쪽 끝까지 깔린 회색 단(목록, 여닫이 없이 늘 열림) / 오른쪽 본문. 도움말·설정·백업이 같이 쓴다. */
export function RailPage({ title, nav, children }: { title: React.ReactNode; nav: React.ReactNode; children: React.ReactNode }) {
  return (
    <div className="flex h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      <nav className={cn("h-full w-[228px] shrink-0 overflow-y-auto px-3 pt-14 pb-6", sunken)}>
        <Eyebrow className="px-3 mb-2">{title}</Eyebrow>
        {nav}
      </nav>
      <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 pb-12">{children}</section>
    </div>
  );
}

/** 회색 자리표시 — 내용이 늦게 올 때만(`useDelayed`) 그린다. 움직이지 않는다. */
export function Skel({ className }: { className?: string }) {
  return <span aria-hidden className={cn("block rounded-md bg-[var(--color-ivory-300)]/70 dark:bg-[var(--color-night-700)]", className)} />;
}

/** `on` 이 `ms` 넘게 이어질 때만 true — 빠른 로컬 읽기가 자리표시를 한 번 번쩍 그리고 사라지지 않게. */
export function useDelayed(on: boolean, ms = 150): boolean {
  const [late, setLate] = useState(false);
  useEffect(() => {
    if (!on) {
      setLate(false);
      return;
    }
    const id = setTimeout(() => setLate(true), ms);
    return () => clearTimeout(id);
  }, [on, ms]);
  return on && late;
}
