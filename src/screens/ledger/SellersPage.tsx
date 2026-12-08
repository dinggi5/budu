// 큰 창의 «데이터 구매처» — 왼쪽: 데이터 디렉터리(항만·국가별 분류) + 거래한 구매처 / 오른쪽: 선택한 공급사 또는 결제 기록.
// 앱은 화면을 열 때 외부 판매자 서버로 자동 요청을 보내지 않는다(정적 카탈로그 + 로컬 파트너 JSON · 수동 도메인 확인만).

import { useMemo, useState } from "react";
import { AlertTriangle, PanelLeft, Plus } from "lucide-react";
import { PLANNED_DIRECTORY_REGIONS, providerPayToForChain } from "@/data/directory";
import { cn } from "@/lib/cn";
import { explorerAddrUrl, useChain } from "@/lib/chain";
import { useDirectory } from "@/lib/directory";
import { shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { useJobNames } from "@/lib/jobNames";
import { dayLabel, fromUnits, money, sellersOf } from "@/lib/ledger";
import { MASK, usePrivacy } from "@/lib/privacy";
import { useContacts } from "@/lib/useContacts";
import type { HistoryEntry, JobView } from "@/lib/types";
import { Addr, Eyebrow, GhostButton, IconButton, PageTitle, Tag, ink, inkSoft, muted, usePref, useWidth } from "@/components/win";
import { DirectoryDetail } from "./DirectoryDetail";
import { DirectoryImportSheet } from "./DirectoryImportSheet";
import { Empty, Library, LibraryItem, Loading, PartialNote, PaymentList } from "./parts";

type Selection = { kind: "dir"; id: string } | { kind: "seller"; key: string };

export function SellersPage({
  entries,
  job,
  partial,
  address,
  suspended,
}: {
  entries: HistoryEntry[] | null;
  job: JobView | null;
  /** 활성 계정 주소 — 예산은 연 계정에서만 쓰인다. */
  address: string;
  /** 읽어 온 내역이 요청한 줄 수만큼 꽉 찼다 — 더 오래된 기록이 있을 수 있어 합계가 «최근 N건 기준» 이다. */
  partial?: number;
  suspended?: boolean;
}) {
  const chain = useChain();
  const { hideBalances: hide } = usePrivacy();
  const names = useJobNames();
  const dir = useDirectory();
  const contacts = useContacts(chain.id);
  const [page, pageW] = useWidth<HTMLDivElement>();
  const wide = pageW >= 690;
  const [lib, setLib] = usePref<"open" | "closed">("sellers.lib", "open");
  const showLib = wide && lib === "open";
  const [portFilter, setPortFilter] = useState<string>("ALL");
  const [importOpen, setImportOpen] = useState(false);

  const sellers = useMemo(() => (entries ? sellersOf(entries) : []), [entries]);
  const effectivePortFilter =
    portFilter === "ALL" || dir.ports.some((pt) => pt.portCode === portFilter) ? portFilter : "ALL";
  const filteredProviders = useMemo(
    () => (effectivePortFilter === "ALL" ? dir.providers : dir.providers.filter((p) => p.port_code === effectivePortFilter)),
    [dir.providers, effectivePortFilter],
  );

  const [picked, setPicked] = useState<Selection | null>(null);
  const activeSelection: Selection | null = useMemo(() => {
    if (picked?.kind === "dir" && filteredProviders.some((p) => p.id === picked.id)) return picked;
    if (picked?.kind === "seller" && sellers.some((x) => x.key === picked.key)) return picked;
    if (filteredProviders[0]) return { kind: "dir", id: filteredProviders[0].id };
    if (effectivePortFilter !== "ALL") return null;
    if (sellers[0]) return { kind: "seller", key: sellers[0].key };
    return null;
  }, [picked, filteredProviders, effectivePortFilter, sellers]);

  const activeProvider =
    activeSelection?.kind === "dir" ? filteredProviders.find((p) => p.id === activeSelection.id) ?? null : null;
  const s =
    activeSelection?.kind === "seller" ? sellers.find((x) => x.key === activeSelection.key) ?? null : null;

  const jobHere = job != null && job.chain_id === chain.id && job.from.trim() === address.trim() ? job : null;
  const approved = new Set((jobHere?.seller_addrs ?? []).map((a) => a.trim()));
  const allowedSet = useMemo(() => new Set((contacts.list ?? []).filter((c) => c.auto).map((c) => c.addr)), [contacts.list]);

  const rows = useMemo(() => {
    if (!s || !entries) return [];
    return entries
      .filter((e) => {
        let host = "";
        try {
          host = e.resource ? new URL(e.resource).host : "";
        } catch {
          host = "";
        }
        return (host || e.to) === s.key;
      })
      .sort((a, b) => b.ts - a.ts);
  }, [s, entries]);

  const library = (
    <Library onCollapse={() => setLib("closed")}>
      <div className="px-3 mb-1.5 flex items-center justify-between gap-2">
        <Eyebrow>{t("데이터 디렉터리", "Data directory")}</Eyebrow>
        <IconButton label={t("외부 데이터 공급사 추가", "Add external data provider")} onClick={() => setImportOpen(true)} className="w-6 h-6">
          <Plus size={14} />
        </IconButton>
      </div>
      {dir.ports.length > 1 && (
        <div className="px-2 mb-2 flex flex-wrap gap-1">
          <button
            type="button"
            onClick={() => setPortFilter("ALL")}
            className={cn(
              "px-2 py-0.5 rounded-full text-sm transition-colors",
              effectivePortFilter === "ALL"
                ? "bg-[var(--color-ok)] text-[var(--color-ok-fg)] font-semibold"
                : cn("bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]", muted),
            )}
          >
            {t("전체", "All")}
          </button>
          {dir.ports.map((pt) => (
            <button
              key={pt.portCode}
              type="button"
              onClick={() => setPortFilter(pt.portCode)}
              className={cn(
                "px-2 py-0.5 rounded-full text-sm transition-colors",
                effectivePortFilter === pt.portCode
                  ? "bg-[var(--color-ok)] text-[var(--color-ok-fg)] font-semibold"
                  : cn("bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]", muted),
              )}
            >
              {t(pt.label, pt.labelEn)}
            </button>
          ))}
        </div>
      )}
      <ul className="flex flex-col gap-0.5">
        {filteredProviders.map((p) => {
          const payTo = providerPayToForChain(p, chain.id);
          const isAllowed = Boolean(payTo && allowedSet.has(payTo));
          return (
            <LibraryItem
              key={p.id}
              on={activeProvider?.id === p.id}
              onPick={() => setPicked({ kind: "dir", id: p.id })}
              name={t(p.name, p.name_en || p.name)}
              meta={t(
                `${t(p.port_label, p.port_label_en || p.port_label)} · ${p.endpoints.length}개${isAllowed ? " · 자동 승인" : ""}`,
                `${t(p.port_label, p.port_label_en || p.port_label)} · ${p.endpoints.length}${isAllowed ? " · Auto-approve" : ""}`,
              )}
              accent={isAllowed}
            />
          );
        })}
      </ul>

      <Eyebrow className="px-3 mt-5 mb-1">{t("거래한 구매처", "Past sellers")}</Eyebrow>
      {sellers.length === 0 ? (
        <p className={cn("px-3 py-1.5 text-sm", muted)}>{t("아직 결제 기록 없음", "No payments yet")}</p>
      ) : (
        <ul className="flex flex-col gap-0.5">
          {sellers.map((x) => (
            <LibraryItem
              key={x.key}
              on={s?.key === x.key}
              onPick={() => setPicked({ kind: "seller", key: x.key })}
              name={x.host || shortenAddress(x.key)}
              meta={t(
                `${x.count}건 · ${hide ? MASK : `${fromUnits(x.paid)} USDC`}`,
                `${x.count} · ${hide ? MASK : `${fromUnits(x.paid)} USDC`}`,
              )}
              accent={jobHere != null && x.payTos.some((a) => approved.has(a.trim()))}
            />
          ))}
        </ul>
      )}
    </Library>
  );

  const compactBar = !showLib && (
    <div className="mb-5 flex flex-wrap items-center gap-2">
      {wide && lib === "closed" && (
        <IconButton label={t("목록 펼치기", "Show list")} onClick={() => setLib("open")}>
          <PanelLeft size={15} />
        </IconButton>
      )}
      <select
        value={activeSelection ? `${activeSelection.kind}:${activeSelection.kind === "dir" ? activeSelection.id : activeSelection.key}` : ""}
        onChange={(e) => {
          const v = e.target.value;
          if (v.startsWith("dir:")) {
            const id = v.slice(4);
            if (!filteredProviders.some((p) => p.id === id)) setPortFilter("ALL");
            setPicked({ kind: "dir", id });
          } else if (v.startsWith("seller:")) {
            setPicked({ kind: "seller", key: v.slice(7) });
          }
        }}
        aria-label={t("데이터 구매처", "Data sources")}
        className={cn("h-8 max-w-full rounded-full px-3 text-md outline-none bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]", ink)}
      >
        <optgroup label={t("데이터 디렉터리", "Data directory")}>
          {dir.providers.map((p) => (
            <option key={p.id} value={`dir:${p.id}`}>
              {t(p.name, p.name_en || p.name)} ({t(p.port_label, p.port_label_en || p.port_label)})
            </option>
          ))}
        </optgroup>
        {sellers.length > 0 && (
          <optgroup label={t("거래한 구매처", "Past sellers")}>
            {sellers.map((x) => (
              <option key={x.key} value={`seller:${x.key}`}>
                {x.host || shortenAddress(x.key)}
              </option>
            ))}
          </optgroup>
        )}
      </select>
      <GhostButton onClick={() => setImportOpen(true)}>
        <Plus size={13} />
        {t("공급사 추가", "Add provider")}
      </GhostButton>
    </div>
  );

  let mainView: React.ReactNode;
  if (activeProvider) {
    mainView = (
      <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 win-native:pt-6 pb-10">
        <div className="mx-auto max-w-[760px]">
          {compactBar}
          {dir.error && <p className="mb-4 text-sm text-[var(--color-danger)]">{dir.error}</p>}
          <DirectoryDetail
            provider={activeProvider}
            contacts={contacts}
            onVerifyDomain={dir.verifyDomain}
            onRemove={async (id) => {
              const err = await dir.removePartner(id);
              if (!err) setPicked(null);
              return err;
            }}
          />
          <div className="mt-8">
            <div className="flex flex-wrap items-center justify-between gap-2 mb-2">
              <Eyebrow>{t("국가·항만별 확장 구조", "Regional & partner expansion")}</Eyebrow>
              <GhostButton onClick={() => setImportOpen(true)}>
                <Plus size={13} />
                {t("외부 데이터 공급사 추가", "Add external data provider")}
              </GhostButton>
            </div>
            <div className="flex flex-wrap gap-1.5">
              {PLANNED_DIRECTORY_REGIONS.map((r) => (
                <Tag key={r.code} tone="idle">
                  {t(r.ko, r.en)}
                </Tag>
              ))}
            </div>
          </div>
        </div>
      </section>
    );
  } else if (s) {
    const okAddrs = s.payTos.filter((a) => approved.has(a.trim()));
    const head = (
      <div>
        {compactBar}
        <Eyebrow className="mb-1">{t("거래한 구매처", "Past seller")}</Eyebrow>
        <PageTitle
          title={s.host || shortenAddress(s.key)}
          sub={t(
            `${s.count}건 · 총 결제 금액 ${hide ? MASK : `${fromUnits(s.paid)} USDC`}`,
            `${s.count} payments · Total paid ${hide ? MASK : `${fromUnits(s.paid)} USDC`}`,
          )}
        />
        <div className={cn("mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm", muted)}>
          <span>{t("받는 주소", "Pays to")}</span>
          {s.payTos.map((a) => (
            <Addr key={a} value={a} explorer={explorerAddrUrl(chain, a)} className={inkSoft} />
          ))}
        </div>
        {(okAddrs.length > 0 || s.payTos.length > 1) && (
          <div className="mt-3 flex flex-wrap gap-1.5">
            {jobHere && okAddrs.length > 0 && (
              <Tag tone="accent">
                {s.payTos.length > 1
                  ? t(
                      `«${names.label(jobHere.job)}» 예산 안에서 ${okAddrs.map(shortenAddress).join(", ")} 로는 창 없이`,
                      `No prompt to ${okAddrs.map(shortenAddress).join(", ")} within «${names.label(jobHere.job)}»`,
                    )
                  : t(`«${names.label(jobHere.job)}» 예산 안에서 창 없이`, `No prompt within «${names.label(jobHere.job)}»`)}
              </Tag>
            )}
            {s.payTos.length > 1 && (
              <Tag tone="bad">
                <AlertTriangle size={10} />
                {t("여러 주소로 돈을 받았습니다", "Paid at more than one address")}
              </Tag>
            )}
          </div>
        )}
        <Eyebrow className="mt-8 mb-2">{t("호출 목록", "Calls")}</Eyebrow>
        <ul className="flex flex-col gap-1">
          {s.paths.map((p) => (
            <li
              key={p.path}
              className="grid grid-cols-[minmax(0,1fr)_auto_72px] gap-x-4 items-center rounded-[10px] px-3 py-2 bg-[var(--color-ivory-200)]/60 dark:bg-[var(--color-night-800)]/70 text-md"
            >
              <span className={cn("min-w-0 truncate", ink)} title={p.path}>
                {p.path}
              </span>
              <span className={cn("text-sm num", muted)}>
                {t(`${p.count}번, 마지막 ${dayLabel(p.last)}`, `${p.count}×, last ${dayLabel(p.last)}`)}
              </span>
              <span className={cn("text-right num text-md", ink)}>{hide ? MASK : money(p.price)}</span>
            </li>
          ))}
        </ul>
        <Eyebrow className="mt-8">{t("결제 목록", "Payments")}</Eyebrow>
      </div>
    );
    mainView = (
      <PaymentList key={s.key} head={head} entries={entries == null ? null : rows} groupDays footer={<PartialNote n={partial} />} />
    );
  } else {
    mainView = (
      <section className="flex-1 min-w-0 h-full overflow-y-auto px-6 min-[1100px]:px-10 pt-14 win-native:pt-6 pb-10">
        {entries == null ? <Loading /> : <Empty title={t("표시할 데이터 구매처가 없습니다.", "No data sources to show.")} />}
      </section>
    );
  }

  return (
    <div ref={page} className="flex h-screen min-w-0 flex-1 bg-[var(--color-ivory-100)] dark:bg-[var(--color-night-900)]">
      {showLib && library}
      {mainView}
      <DirectoryImportSheet
        open={importOpen}
        suspended={suspended}
        onClose={() => setImportOpen(false)}
        onImport={dir.importPartner}
      />
    </div>
  );
}
