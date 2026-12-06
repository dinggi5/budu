// 장부 페이지들이 같이 쓰는 조각 — 결제 줄(누르면 아래로 펼쳐지는 세부)·목록 틀·영수증 내보내기·빈 화면.
// 데이터는 WalletScreen 이 읽는 내역(`get_history`)과 작업 예산(`job_status`)뿐이다. 금액·상태 판정은 lib/ledger.ts 한 곳.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Briefcase, PanelLeft } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { useJobNames } from "@/lib/jobNames";
import { dayLabel, type Group } from "@/lib/ledger";
import type { HistoryEntry } from "@/lib/types";
import { IconButton, Selectable, Skel, faint, ink, inkSoft, muted, sunken, useDelayed } from "@/components/win";
import { PaymentRow } from "./PaymentRow";

export { PaymentRow, PaymentDetail } from "./PaymentRow";

// ── 공용 ──────────────────────────────────────────────────────────────────────────────

/** 장부의 «어디를 보나» — 모든 결제 · 작업 하나 · 작업 없는 결제. */
export type Scope = "all" | "nojob" | `job:${string}`;

/** 결제 한 줄의 열쇠 — 서명(detail)이 결제마다 다르다. 차단·실패는 사유라 겹칠 수 있어 시각·금액·주소를 같이. */
export function entryKey(e: HistoryEntry): string {
  // 상태는 넣지 않는다 — 보는 중에 «정산 대기» 가 «체인 확인» 으로 바뀌어도 상세가 닫히지 않게. detail 은 서명이라 정산 전후 같다.
  // 고유 번호가 있으면 그것 — 같은 초·금액·받는 곳·사유인 두 기록(막힌 줄 등)이 한 줄처럼 같이 펼쳐지지 않게.
  if (e.id) return e.id;
  return `${e.ts}|${e.amount}|${e.to}|${e.detail}`;
}

/** 영수증 CSV 내려받기 — 작업 하나. 결과(저장됨·오류)는 부르는 쪽이 한 줄로 보인다. */
export function useReceipt() {
  const [saved, setSaved] = useState<string | null>(null);
  const [err, setErr] = useState<{ job: string; msg: string } | null>(null);
  // 안내는 잠깐만 — 계속 남으면 그 자리의 «긴급 잠금 중» 같은 상태 줄을 영영 가린다.
  // 오류는 다음 시도까지 남긴다 — 긴 경로·권한 메시지를 다 읽기 전에 사라지면 안 된다.
  useEffect(() => {
    if (!saved) return;
    const h = setTimeout(() => setSaved(null), 5000);
    return () => clearTimeout(h);
  }, [saved]);
  async function save(job: string) {
    setErr(null);
    setSaved(null);
    try {
      const path = await invoke<string>("export_job_receipt", { job });
      setSaved(job);
      revealItemInDir(path).catch(() => {});
    } catch (e) {
      setErr({ job, msg: String(e) });
    }
  }
  function note(job: string): React.ReactNode {
    if (err?.job === job) return <span className="text-[var(--color-danger)]">{err.msg}</span>;
    if (saved === job) return t("영수증을 다운로드 폴더에 저장했습니다", "Receipt saved to Downloads");
    return null;
  }
  return { save, note };
}

/** 처음 읽는 중 — 150ms 안에 오면 아무것도 안 그리고, 늦으면 회색 줄 셋. */
export function Loading() {
  const late = useDelayed(true);
  if (!late) return null;
  return (
    <div className="flex flex-col gap-4" role="status" aria-label={t("불러오는 중", "Loading")}>
      {[0, 1, 2].map((i) => (
        <div key={i} className="flex items-center justify-between gap-6">
          <Skel className="h-3.5 w-2/5" />
          <Skel className="h-3.5 w-16" />
        </div>
      ))}
    </div>
  );
}

export function Empty({ title, body }: { title: string; body?: string }) {
  return (
    <p className={cn("text-md leading-relaxed", muted)}>
      {title}
      {body && (
        <>
          <br />
          <span className={cn("text-md", faint)}>{body}</span>
        </>
      )}
    </p>
  );
}

/** 합계가 잘린 내역 기준일 때 한 줄 — 영수증 CSV 는 전체를 읽으니 화면 합계와 다를 수 있다. */
export function PartialNote({ n, onMore }: { n?: number; onMore?: () => void }) {
  if (!n) return null;
  return (
    <p className={cn("text-sm leading-relaxed", muted)}>
      {t(`최근 ${n}건 기준입니다. 영수증 CSV 는 전체로 셉니다.`, `Based on the latest ${n} records. Receipt CSVs count everything.`)}{" "}
      {onMore && (
        <button type="button" onClick={onMore} className="underline underline-offset-2 hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]">
          {t("더 오래된 기록 읽기", "Load older")}
        </button>
      )}
    </p>
  );
}

export function groupMeta(g: Pick<Group, "rows" | "first" | "last" | "pending">): string {
  const days = dayLabel(g.first) === dayLabel(g.last) ? dayLabel(g.last) : `${dayLabel(g.first)} – ${dayLabel(g.last)}`;
  const pending = g.pending > 0 ? t(`, 대기 ${g.pending}건`, `, ${g.pending} pending`) : "";
  return t(`${g.rows.length}건 ${days}${pending}`, `${g.rows.length} on ${days}${pending}`);
}

/** 결제 목록 — 줄을 누르면 그 아래로 세부가 펼쳐진다(한 번에 하나, 다시 누르거나 Esc 로 접힘). */
export function PaymentList({
  head,
  entries,
  chainId,
  groupDays,
  showJob,
  footer,
}: {
  head: React.ReactNode;
  entries: HistoryEntry[] | null;
  chainId?: number;
  groupDays?: boolean;
  showJob?: boolean;
  footer?: React.ReactNode;
}) {
  const names = useJobNames();
  const [picked, setPicked] = useState<string | null>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // 입력 칸의 Esc(이름 고치기 취소)나 대화 상자(승인 시트)가 떠 있을 때는 펼친 세부를 건드리지 않는다.
      if (e.key !== "Escape" || e.defaultPrevented) return;
      const el = e.target as HTMLElement | null;
      if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT")) return;
      if (document.querySelector('[role="dialog"],[role="alertdialog"],[aria-modal="true"]')) return;
      setPicked(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return (
    <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 pb-10">
      <div className="mx-auto max-w-[760px]">
        {head}
        <div className="mt-7">
          {entries == null ? (
            <Loading />
          ) : entries.length === 0 ? (
            <Empty title={t("아직 결제가 없습니다.", "No payments yet.")} />
          ) : (
            <ul className="-mx-3">
              {entries.map((e, i) => {
                const newDay = groupDays && (i === 0 || dayLabel(entries[i - 1].ts) !== dayLabel(e.ts));
                const k = entryKey(e);
                const job = (e.job ?? "").trim();
                return (
                  <FragmentWithDay key={`${k}-${i}`} day={newDay ? dayLabel(e.ts) : null} first={i === 0}>
                    <PaymentRow
                      entry={e}
                      chainId={chainId}
                      on={picked === k}
                      onPick={() => setPicked(picked === k ? null : k)}
                      jobLabel={showJob && job ? names.label(job) : undefined}
                    />
                  </FragmentWithDay>
                );
              })}
            </ul>
          )}
          {footer && <div className="mt-6">{footer}</div>}
        </div>
      </div>
    </section>
  );
}

export function FragmentWithDay({ day, first, children }: { day: string | null; first: boolean; children: React.ReactNode }) {
  return (
    <>
      {day && (
        <li aria-hidden className={cn("px-3 pb-1 text-sm font-semibold", muted, first ? "pt-0" : "pt-6")}>
          {day}
        </li>
      )}
      {children}
    </>
  );
}

export function LibraryItem({
  on,
  onPick,
  name,
  meta,
  accent,
}: {
  on: boolean;
  onPick: () => void;
  name: string;
  meta: string;
  accent?: boolean;
}) {
  return (
    <li>
      <Selectable on={on} onClick={onPick} className="px-3 py-2">
        <span className="flex items-center gap-2 min-w-0">
          {accent && <Briefcase size={13} className="shrink-0 text-[var(--color-ok)]" />}
          <span className={cn("truncate text-md", on ? cn(ink, "font-semibold") : inkSoft)} title={name}>
            {name}
          </span>
        </span>
        <span className={cn("block text-sm num truncate", muted)}>{meta}</span>
      </Selectable>
    </li>
  );
}

/** 왼쪽 단의 틀 — 가라앉은 판, 위 56px 는 신호등 아래 끌기 띠. */
export function Library({ children, onCollapse }: { children: React.ReactNode; onCollapse: () => void }) {
  return (
    <nav className={cn("h-full w-[228px] shrink-0 overflow-y-auto px-3 pt-12 pb-6", sunken)}>
      <div className="flex justify-end px-1 mb-1">
        <IconButton label={t("목록 접기", "Hide list")} onClick={onCollapse}>
          <PanelLeft size={15} />
        </IconButton>
      </div>
      {children}
    </nav>
  );
}

export function Fact({ title, value }: { title: string; value: string }) {
  return (
    <div className="min-w-0">
      <div className={cn("text-sm mb-2", muted)}>{title}</div>
      <div className={cn("num text-lg font-semibold", ink)}>{value}</div>
    </div>
  );
}
