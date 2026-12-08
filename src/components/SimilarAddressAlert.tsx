// 유사 주소 경고 배너 + 글자 단위 비교 UI (주소 오염 탐지 — 토글 없이 상시 활성).
//
// 화이트리스트 등록 · 직접 송금 · 결제 승인 창 3곳에서 같은 모양으로 쓴다.
// 색은 회색 + --color-danger 만 쓰고, 글자 크기는 text-sm / text-md 만 쓴다(PLAN §5).

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle, Check, ShieldAlert } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import type { SimilarCheck, SimilarMatch } from "@/lib/types";

const BASE58_ADDR = /^[1-9A-HJ-NP-Za-km-z]{32,44}$/;

export type DiffSeg = { text: string; diff: boolean };

function pushSeg(out: DiffSeg[], ch: string, diff: boolean) {
  const last = out[out.length - 1];
  if (last && last.diff === diff) {
    last.text += ch;
  } else {
    out.push({ text: ch, diff });
  }
}

/** 두 주소에서 정확히 같은 앞·뒤 구간을 맞추고, 다른 글자(대소문자 차이 포함)만 `diff: true` 로 표시한다. */
export function diffAddressPair(known: string, input: string): { knownSegs: DiffSeg[]; inputSegs: DiffSeg[] } {
  const a = known.trim();
  const b = input.trim();
  const minLen = Math.min(a.length, b.length);
  let pre = 0;
  while (pre < minLen && a[pre] === b[pre]) pre++;
  let suf = 0;
  const maxSuf = minLen - pre;
  while (suf < maxSuf && a[a.length - 1 - suf] === b[b.length - 1 - suf]) suf++;

  const midA = a.slice(pre, a.length - suf);
  const midB = b.slice(pre, b.length - suf);
  const knownSegs: DiffSeg[] = [];
  const inputSegs: DiffSeg[] = [];

  if (pre > 0) {
    knownSegs.push({ text: a.slice(0, pre), diff: false });
    inputSegs.push({ text: b.slice(0, pre), diff: false });
  }
  const midLen = Math.max(midA.length, midB.length);
  for (let i = 0; i < midLen; i++) {
    const ca = midA[i];
    const cb = midB[i];
    const same = ca !== undefined && cb !== undefined && ca === cb;
    if (ca !== undefined) pushSeg(knownSegs, ca, !same);
    if (cb !== undefined) pushSeg(inputSegs, cb, !same);
  }
  if (suf > 0) {
    knownSegs.push({ text: a.slice(a.length - suf), diff: false });
    inputSegs.push({ text: b.slice(b.length - suf), diff: false });
  }
  return { knownSegs, inputSegs };
}

function sourceLabel(m: SimilarMatch): string {
  const base =
    m.source === "account"
      ? t("내 계정", "My account")
      : m.source === "whitelist"
        ? t("화이트리스트", "Whitelist")
        : m.source === "payment"
          ? t("이전 결제", "Past payment")
          : t("이전 송금", "Past send");
  return m.label ? `${base} · ${m.label}` : base;
}

/** 주소가 솔라나 형식이면 백엔드 로컬 코퍼스와 대조한다(입력 디바운스 + 체인·주소 스코프 가드). */
export function useSimilarAddress(
  address: string,
  chainId: number | null | undefined,
  options?: { account?: number | null; disabled?: boolean; debounceMs?: number },
): {
  matches: SimilarMatch[];
  unreadable: boolean;
  checking: boolean;
  checkedFor: string | null;
  confirmed: boolean;
  setConfirmed: (v: boolean) => void;
} {
  const trimmed = address.trim();
  const valid = !options?.disabled && BASE58_ADDR.test(trimmed);
  const debounceMs = options?.debounceMs ?? 120;
  const account = options?.account ?? null;
  const seq = useRef(0);
  const [confirmed, setConfirmed] = useState(false);
  const [res, setRes] = useState<{
    key: string;
    matches: SimilarMatch[];
    unreadable: boolean;
  } | null>(null);

  const key = valid ? `${chainId ?? "active"}:${account ?? "any"}:${trimmed}` : null;

  useEffect(() => {
    setConfirmed(false);
    if (!valid || !key) {
      seq.current += 1;
      setRes(null);
      return;
    }
    const mine = ++seq.current;
    const run = () => {
      invoke<SimilarCheck>("check_similar_address", {
        address: trimmed,
        chainId: chainId ?? null,
        account,
      })
        .then((r) => {
          if (seq.current === mine) setRes({ key, matches: r.matches, unreadable: r.unreadable });
        })
        .catch(() => {
          if (seq.current === mine) setRes({ key, matches: [], unreadable: true });
        });
    };
    if (debounceMs <= 0) {
      run();
      return () => {
        seq.current += 1;
      };
    }
    const timer = window.setTimeout(run, debounceMs);
    return () => {
      window.clearTimeout(timer);
    };
  }, [valid, key, trimmed, chainId, account, debounceMs]);

  const current = key && res && res.key === key ? res : null;
  return {
    matches: current?.matches ?? [],
    unreadable: current?.unreadable ?? false,
    checking: Boolean(key && !current),
    checkedFor: current ? trimmed : null,
    confirmed,
    setConfirmed,
  };
}

function SegmentedAddr({ segs }: { segs: DiffSeg[] }) {
  return (
    <span className="font-mono text-sm break-all leading-relaxed text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
      {segs.map((s, i) =>
        s.diff ? (
          <mark
            key={i}
            className="rounded-sm bg-[var(--color-danger)]/15 text-[var(--color-danger)] font-semibold"
          >
            {s.text}
          </mark>
        ) : (
          <span key={i}>{s.text}</span>
        ),
      )}
    </span>
  );
}

export function SimilarAddressAlert({
  input,
  matches,
  unreadable = false,
  showUnreadable = false,
  inputLabel,
  confirmed,
  onConfirmedChange,
  className,
}: {
  input: string;
  matches: SimilarMatch[];
  unreadable?: boolean;
  /** 유사 일치가 없을 때도 코퍼스 읽기 실패 안내를 보일지(승인 창용). */
  showUnreadable?: boolean;
  inputLabel?: string;
  confirmed?: boolean;
  onConfirmedChange?: (v: boolean) => void;
  className?: string;
}) {
  if (matches.length === 0) {
    if (!showUnreadable || !unreadable) return null;
    return (
      <p className={cn("flex items-start gap-1.5 text-sm leading-snug text-[var(--color-danger)]", className)}>
        <AlertTriangle size={12} className="shrink-0 mt-px" />
        <span>
          {t(
            "일부 로컬 기록을 읽지 못해 유사 주소 확인이 완전하지 않습니다. 받는 주소를 끝까지 확인하십시오.",
            "Some local records couldn't be read, so the lookalike address check is incomplete. Verify the full address.",
          )}
        </span>
      </p>
    );
  }

  const label = inputLabel ?? t("입력", "Entered");
  return (
    <div
      role="alert"
      className={cn(
        "rounded-[var(--radius-card)] bg-[var(--color-danger)]/10 px-3.5 py-3 text-sm",
        className,
      )}
    >
      <div className="flex items-start gap-2 text-[var(--color-danger)]">
        <ShieldAlert size={14} className="shrink-0 mt-0.5" />
        <div className="min-w-0">
          <p className="font-semibold leading-snug">
            {t("기존 주소와 앞뒤가 비슷한 다른 주소입니다", "This address looks similar to a known address")}
          </p>
          <p className="mt-0.5 leading-snug text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)]">
            {t(
              "앞뒤 몇 글자만 맞춘 사칭 주소일 수 있습니다. 빨간색으로 표시된 다른 글자를 확인하십시오.",
              "This may be a lookalike address. Check the differing characters highlighted in red.",
            )}
          </p>
        </div>
      </div>

      <div className="mt-2.5 flex flex-col gap-2">
        {matches.map((m) => {
          const { knownSegs, inputSegs } = diffAddressPair(m.address, input);
          return (
            <div
              key={m.address}
              className="rounded-lg bg-[var(--color-ivory-50)]/80 dark:bg-[var(--color-night-900)]/70 px-2.5 py-2"
            >
              <p className="text-sm font-semibold text-[var(--color-ink-500)]">{sourceLabel(m)}</p>
              <div className="mt-1 grid grid-cols-[auto_minmax(0,1fr)] gap-x-2 gap-y-1 items-baseline">
                <span className="text-sm text-[var(--color-ink-500)] shrink-0">{t("기존", "Known")}</span>
                <SegmentedAddr segs={knownSegs} />
                <span className="text-sm text-[var(--color-danger)] shrink-0">{label}</span>
                <SegmentedAddr segs={inputSegs} />
              </div>
            </div>
          );
        })}
      </div>

      {onConfirmedChange && (
        <label className="mt-2.5 flex items-start gap-2 cursor-pointer select-none text-sm text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
          <input
            type="checkbox"
            checked={Boolean(confirmed)}
            onChange={(e) => onConfirmedChange(e.target.checked)}
            className="peer sr-only"
          />
          <span
            aria-hidden="true"
            className={cn(
              "mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-[5px] border transition-colors",
              "peer-focus-visible:outline peer-focus-visible:outline-2 peer-focus-visible:outline-transparent",
              "peer-focus-visible:ring-2 peer-focus-visible:ring-[var(--color-danger)]/45 peer-focus-visible:ring-offset-1",
              "peer-focus-visible:ring-offset-[var(--color-ivory-50)] dark:peer-focus-visible:ring-offset-[var(--color-night-900)]",
              confirmed
                ? "border-[var(--color-danger)] bg-[var(--color-danger)] text-[var(--color-danger-fg)]"
                : "border-[var(--color-danger)]/50 bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-900)]",
            )}
          >
            {confirmed && <Check size={11} strokeWidth={2.75} />}
          </span>
          <span>
            {t(
              "기존 주소와 다른 주소임을 전체 글자로 확인했습니다.",
              "I checked the full address and confirmed it is different from the known address.",
            )}
          </span>
        </label>
      )}
    </div>
  );
}
