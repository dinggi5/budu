// 큰 창의 «결제 내역» — 2단: 왼쪽 = «프로젝트» 한 묶음(전체 결제 내역 · 진행 중인 프로젝트 · 지난 프로젝트 · 프로젝트 없음 — 같은 위계) /
// 오른쪽 = 고른 범위의 결제. 결제를 누르면 그 줄 아래로 세부가 펼쳐진다(옆에 셋째 단을 만들지 않는다).
// 고른 항목은 회색 둥근 면, 목록 사이 선은 아주 옅게, 묶음 머리엔 선이 없다.

import { useEffect, useMemo, useState } from "react";
import { Download, FileSpreadsheet, PanelLeft } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { useJobMeta } from "@/lib/jobMeta";
import { renameJob, useJobNames } from "@/lib/jobNames";
import { fromUnits, groupEntries, money, ratio, type Group } from "@/lib/ledger";
import { MASK, usePrivacy } from "@/lib/privacy";
import { paidToday, todayStart, useSavingsToday } from "@/lib/savings";
import type { HistoryEntry, JobView } from "@/lib/types";
import { Eyebrow, Gauge, GhostButton, IconButton, PageTitle, RenameField, ink, muted, usePref, useWidth } from "@/components/win";
import { ExportReportSheet } from "./ExportReportSheet";
import { TradeMetaBar } from "./TradeMetaBar";
import { Fact, Library, LibraryItem, PartialNote, PaymentList, groupMeta, useReceipt, type Scope } from "./parts";

// ── 왼쪽 단 ───────────────────────────────────────────────────────────────────────────



// ── 내역(장부) ─────────────────────────────────────────────────────────────────────────

export function LedgerPage({
  entries,
  historyChainId,
  job,
  locked,
  scope,
  onScope,
  onEnd,
  ended,
  onResume,
  onMore,
  partial,
  suspended,
}: {
  entries: HistoryEntry[] | null;
  historyChainId?: number;
  job: JobView | null;
  locked: boolean;
  scope: Scope;
  onScope: (s: Scope) => void;
  onEnd: () => void;
  /** 방금 끝낸 예산 — «다시 열기» 로 되돌린다. */
  ended: JobView | null;
  onResume: () => void;
  onMore?: () => void;
  partial?: number;
  suspended?: boolean;
}) {
  const chain = useChain();
  const { hideBalances } = usePrivacy();
  const amt = (v: string) => (hideBalances ? MASK : v);
  const names = useJobNames();
  const tradeMeta = useJobMeta();
  const receipt = useReceipt();
  const savings = useSavingsToday();
  const [exportTarget, setExportTarget] = useState<{ job: string | null; title?: string } | null>(null);
  const [page, pageW] = useWidth<HTMLDivElement>();
  const wide = pageW >= 690;
  const [lib, setLib] = usePref<"open" | "closed">("ledger.lib", "open");
  const showLib = wide && lib === "open";

  const groups = useMemo(() => (entries ? groupEntries(entries) : []), [entries]);
  const jobGroups = groups.filter((g) => g.job);
  const noJob = useMemo(() => (entries ?? []).filter((e) => !(e.job ?? "").trim()).sort((a, b) => b.ts - a.ts), [entries]);
  const all = useMemo(() => (entries ? [...entries].sort((a, b) => b.ts - a.ts) : null), [entries]);
  const openLabel = job?.job ?? null;
  const past = jobGroups.filter((g) => g.job !== openLabel);
  const paidAll = groups.reduce((s, g) => s + g.paid, 0n);
  const paidNoJob = groups.filter((g) => !g.job).reduce((s, g) => s + g.paid, 0n);

  // 고른 작업이 사라졌으면(끝내고 기록에도 없음) «모든 결제» 로.
  const scopeJob = scope.startsWith("job:") ? scope.slice(4) : null;
  const scopeLost = scopeJob != null && scopeJob !== openLabel && !jobGroups.some((g) => g.job === scopeJob) && entries != null;
  useEffect(() => {
    if (scopeLost) onScope("all");
  }, [scopeLost, onScope]);

  const listEntries: HistoryEntry[] | null =
    entries == null ? null : scope === "all" ? all : scope === "nojob" ? noJob : (jobGroups.find((g) => g.job === scopeJob)?.rows ?? []);

  const jobMeta = (g?: Group) => (g ? t(`${g.rows.length}건 · ${amt(fromUnits(g.paid))} USDC`, `${g.rows.length} · ${amt(fromUnits(g.paid))} USDC`) : t("아직 결제 없음", "No payments yet"));

  // 다른 화면(데이터 구매처 · AI 연결)처럼 왼쪽 위에 묶음 이름 하나, 그 아래 줄들은 모두 같은 위계.
  // 진행 중인 프로젝트는 초록 가방 아이콘으로 가른다.
  const library = (
    <Library onCollapse={() => setLib("closed")}>
      <Eyebrow className="px-3 mb-1">{t("프로젝트", "Projects")}</Eyebrow>
      <ul className="flex flex-col gap-0.5">
        <LibraryItem
          on={scope === "all"}
          onPick={() => onScope("all")}
          name={t("전체 결제 내역", "All payments")}
          meta={entries ? t(`${entries.length}건 · ${amt(fromUnits(paidAll))} USDC`, `${entries.length} · ${amt(fromUnits(paidAll))} USDC`) : "…"}
        />
        {openLabel && (
          <LibraryItem
            accent={!locked}
            on={scope === `job:${openLabel}`}
            onPick={() => onScope(`job:${openLabel}`)}
            name={names.label(openLabel)}
            meta={locked ? t("긴급 잠금 중", "Emergency lock on") : t(`${amt(money(job!.left))} 남음`, `${amt(money(job!.left))} left`)}
          />
        )}
        {past.map((g) => (
          <LibraryItem key={g.key} on={scope === `job:${g.job}`} onPick={() => onScope(`job:${g.job}`)} name={names.label(g.job)} meta={jobMeta(g)} />
        ))}
        {noJob.length > 0 && (
          <LibraryItem
            on={scope === "nojob"}
            onPick={() => onScope("nojob")}
            name={t("미분류", "Uncategorized")}
            meta={t(`${noJob.length}건 · ${amt(fromUnits(paidNoJob))} USDC`, `${noJob.length} · ${amt(fromUnits(paidNoJob))} USDC`)}
          />
        )}
      </ul>
    </Library>
  );

  // 좁을 때(왼쪽 단이 없을 때) 고르는 칸.
  const scopeSelect = !showLib && (
    <div className="mb-5 flex items-center gap-2">
      {wide && lib === "closed" && (
        <IconButton label={t("목록 펼치기", "Show list")} onClick={() => setLib("open")}>
          <PanelLeft size={15} />
        </IconButton>
      )}
      <select
        value={scope}
        onChange={(e) => onScope(e.target.value as Scope)}
        aria-label={t("볼 프로젝트", "Project to show")}
        className={cn(
          "h-8 max-w-full rounded-full px-3 text-md outline-none",
          "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]",
          ink,
        )}
      >
        <option value="all">{t("전체 결제 내역", "All payments")}</option>
        {openLabel && <option value={`job:${openLabel}`}>{names.label(openLabel)}</option>}
        {past.map((g) => (
          <option key={g.key} value={`job:${g.job}`}>
            {names.label(g.job)}
          </option>
        ))}
        {noJob.length > 0 && <option value="nojob">{t("미분류", "Uncategorized")}</option>}
      </select>
    </div>
  );

  let head: React.ReactNode;
  if (scope === "all") {
    // 오늘의 사용량과 캐시가 막은 중복 결제 — 로딩/오류/잘림을 0건과 구분한다.
    const paid = paidToday(entries, todayStart());
    const paidLabel = entries === null ? "…" : partial ? `${paid}+` : `${paid}`;
    const savingsText = savings.error
      ? t("절약 기록 확인 실패", "couldn't read savings")
      : !savings.loaded
        ? t("중복 확인 중…", "checking repeats…")
        : savings.count > 0
          ? t(
              `중복 ${savings.count}건 · ${amt(fromUnits(savings.saved))} USDC 절약 (체인 전체)`,
              `${savings.count} repeats · ${amt(fromUnits(savings.saved))} USDC saved (chain-wide)`,
            )
          : null;
    head = (
      <PageTitle
        title={t("전체 결제 내역", "All payments")}
        sub={
          <span className="num">
            {savingsText
              ? t(`오늘 결제 ${paidLabel}건 · ${savingsText}`, `Today: ${paidLabel} paid · ${savingsText}`)
              : t(`오늘 결제 ${paidLabel}건`, `Today: ${paidLabel} paid`)}
          </span>
        }
        aside={
          <GhostButton onClick={() => setExportTarget({ job: null })}>
            <FileSpreadsheet size={13} />
            {t("정산서·ERP", "Export ERP")}
          </GhostButton>
        }
      />
    );
  } else if (scope === "nojob") {
    head = (
      <PageTitle
        title={t("미분류", "Uncategorized")}
        sub={t("프로젝트가 지정되지 않은 결제입니다.", "Payments not assigned to a project.")}
      />
    );
  } else {
    const label = scopeJob!;
    const g = jobGroups.find((x) => x.job === label);
    const isOpen = label === openLabel && job != null;
    const note = receipt.note(label);
    head = (
      <div>
        <Eyebrow className="mb-1">{isOpen ? t("진행 중인 프로젝트", "Project in progress") : t("지난 프로젝트", "Past project")}</Eyebrow>
        <RenameField key={label} value={names.label(label)} placeholder={label} onSave={(n) => renameJob(label, n, chain.id)} />
        <div className="mt-2 flex flex-wrap items-center justify-between gap-x-4 gap-y-3">
          <p className={cn("min-w-0 text-md num", muted)}>
            {note ??
              [names.renamed(label) ? t(`AI 이름표 ${label}`, `AI label ${label}`) : null, g ? `${groupMeta(g)} · ${amt(fromUnits(g.paid))} USDC` : null]
                .filter(Boolean)
                .join("  ·  ")}
          </p>
          <div className="shrink-0 flex items-center gap-2">
            <GhostButton onClick={() => setExportTarget({ job: label, title: names.label(label) })}>
              <FileSpreadsheet size={13} />
              {t("정산서·ERP", "Export ERP")}
            </GhostButton>
            <GhostButton onClick={() => void receipt.save(label)}>
              <Download size={13} />
              CSV
            </GhostButton>
            {isOpen && <GhostButton onClick={onEnd}>{t("끝내기", "End")}</GhostButton>}
            {!isOpen && !locked && ended?.job === label && <GhostButton onClick={onResume}>{t("다시 열기", "Reopen")}</GhostButton>}
          </div>
        </div>
        <TradeMetaBar job={label} meta={tradeMeta.get(label)} />
        {isOpen && (
          <>
            <div className="mt-8 grid grid-cols-1 min-[560px]:grid-cols-2 gap-8">
              <Gauge
                title={t("예산", "Budget")}
                total={amt(money(job!.budget))}
                value={locked ? t("긴급 잠금 중, 결제 멈춤", "Emergency lock on, paused") : t(`${amt(money(job!.left))} 남음`, `${amt(money(job!.left))} left`)}
                fill={locked ? 0 : ratio(job!.left, job!.budget)}
                muted={locked}
              />
              <Fact title={t("구매처", "Sources")} value={t(`${job!.sellers}곳`, `${job!.sellers}`)} />
            </div>
          </>
        )}
      </div>
    );
  }

  return (
    <div ref={page} className="flex h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      {showLib && library}
      <PaymentList
        key={scope}
        head={
          <>
            {scopeSelect}
            {head}
          </>
        }
        entries={listEntries}
        chainId={historyChainId}
        groupDays
        showJob={scope === "all"}
        footer={<PartialNote n={partial} onMore={onMore} />}
      />
      <ExportReportSheet
        open={exportTarget !== null}
        suspended={suspended}
        job={exportTarget?.job ?? null}
        jobTitle={exportTarget?.title}
        onClose={() => setExportTarget(null)}
      />
    </div>
  );
}
