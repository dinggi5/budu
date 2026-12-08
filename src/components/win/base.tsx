import { useEffect, useLayoutEffect, useState } from "react";
import { cn } from "@/lib/cn";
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
  className,
  children,
}: {
  label: string;
  onClick: () => void;
  on?: boolean;
  disabled?: boolean;
  className?: string;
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
        className,
      )}
    >
      {children}
    </button>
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

/** 큰 창 하위 화면의 2단 틀 — 왼쪽 끝까지 깔린 회색 단(목록, 여닫이 없이 늘 열림) / 오른쪽 본문. 도움말·설정·백업이 같이 쓴다. */
export function RailPage({
  title,
  nav,
  navFooter,
  children,
}: {
  title: React.ReactNode;
  nav: React.ReactNode;
  navFooter?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div className="flex h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      <nav className={cn("h-full w-[228px] shrink-0 overflow-y-auto px-3 pt-14 win-native:pt-6 pb-6 flex flex-col", sunken)}>
        <Eyebrow className="px-3 mb-2">{title}</Eyebrow>
        <div className="flex-1">{nav}</div>
        {navFooter && <div className="mt-4 pt-2 shrink-0">{navFooter}</div>}
      </nav>
      <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 win-native:pt-6 pb-12">{children}</section>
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
