// 설정 «거래처 주소록» — 펼쳐서 주소를 회사별로 묶어 보고, 별칭·회사를 붙이고, 주소마다 자동 승인을 켜고 끈다.
// 옛 «화이트리스트» 목록의 자리다: 자동 승인을 켠 주소가 곧 화이트리스트이고, 옛 목록의 주소는 그대로 보인다.

import { useEffect, useId, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronDown } from "lucide-react";
import { cn } from "@/lib/cn";
import { SimilarAddressAlert, useSimilarAddress } from "@/components/SimilarAddressAlert";
import { inputBase, Switch } from "@/components/ui";
import { t } from "@/lib/i18n";
import type { SimilarCheck, SimilarMatch } from "@/lib/types";
import type { Contact, ContactDraft, Contacts } from "@/lib/useContacts";
import { RowGroup } from "./Section";
import { CompanyHeader, ContactRow, keys, LABEL_MAX, labelInput } from "./ContactRow";

/** 회사별 묶음 — 이름 순, 회사를 정하지 않은 주소는 맨 뒤. */
function byCompany(list: Contact[]): { company: string; items: Contact[] }[] {
  const map = new Map<string, Contact[]>();
  for (const c of list) {
    const items = map.get(c.company);
    if (items) items.push(c);
    else map.set(c.company, [c]);
  }
  return [...map.entries()]
    .sort(([a], [b]) => (a === "" ? 1 : b === "" ? -1 : a.localeCompare(b)))
    .map(([company, items]) => ({ company, items }));
}

/** 주소 추가 — 주소·별칭·회사와 자동 승인 여부. 자동 승인을 켜 두지 않으면 이름표만 붙은 주소로 들어간다. */
function AddContact({
  companyListId,
  chainId,
  disabled,
  ready,
  exists,
  onAdd,
}: {
  companyListId: string;
  chainId?: number;
  disabled: boolean;
  /** 목록을 읽었다 — 그 전에는 이미 있는 주소인지 알 수 없어 추가를 막는다. */
  ready: boolean;
  exists: (addr: string) => boolean;
  onAdd: (c: ContactDraft) => Promise<string | null>;
}) {
  const [addr, setAddr] = useState("");
  const [name, setName] = useState("");
  const [company, setCompany] = useState("");
  const [auto, setAuto] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [similarConfirmed, setSimilarConfirmed] = useState(false);
  const [submitCheck, setSubmitCheck] = useState<{ addr: string; matches: SimilarMatch[]; unreadable: boolean } | null>(null);

  const trimmedAddr = addr.trim();
  const similar = useSimilarAddress(addr, chainId, { disabled });
  const activeMatches =
    similar.matches.length > 0
      ? similar.matches
      : submitCheck && submitCheck.addr === trimmedAddr
        ? submitCheck.matches
        : [];
  const activeUnreadable =
    similar.unreadable || (submitCheck !== null && submitCheck.addr === trimmedAddr && submitCheck.unreadable);

  useEffect(() => {
    setSimilarConfirmed(false);
    setSubmitCheck(null);
  }, [trimmedAddr, chainId]);

  async function add() {
    const a = trimmedAddr;
    if (!a || busy || !ready) return;
    if (activeMatches.length > 0 && !similarConfirmed) return;
    // 이미 있는 주소를 다시 넣으면 붙여 둔 이름표가 덮인다 — 목록에서 고치게 한다.
    if (exists(a)) {
      setErr(t("이미 주소록에 있는 주소입니다. 목록에서 수정해 주십시오.", "That address is already in the address book. Edit it in the list."));
      return;
    }
    setBusy(true);
    setErr(null);
    // 빠르게 붙여넣고 Enter 를 눌렀을 때도 유사 주소 검사를 건너뛰지 않는다.
    if (similar.checkedFor !== a && !similarConfirmed) {
      try {
        const res = await invoke<SimilarCheck>("check_similar_address", {
          address: a,
          chainId: chainId ?? null,
          account: null,
        });
        if (res.matches.length > 0 || (res.unreadable && !activeUnreadable)) {
          setSubmitCheck({ addr: a, matches: res.matches, unreadable: res.unreadable });
          setBusy(false);
          return;
        }
      } catch {
        if (!activeUnreadable) {
          setSubmitCheck({ addr: a, matches: [], unreadable: true });
          setBusy(false);
          return;
        }
      }
    }
    const e = await onAdd({ addr: a, name, company, auto: auto || undefined });
    setBusy(false);
    setErr(e);
    if (!e) {
      setAddr("");
      setName("");
      setCompany("");
      setAuto(false);
      setSimilarConfirmed(false);
      setSubmitCheck(null);
    }
  }
  const onEnter = keys(() => void add());
  const autoLabel = t("자동 승인 허용", "Allow auto-approve");

  return (
    <div className="flex flex-col gap-2">
      <input
        value={addr}
        onChange={(e) => {
          setAddr(e.target.value);
          setErr(null);
        }}
        onKeyDown={onEnter}
        placeholder={t("솔라나 주소", "Solana address")}
        aria-label={t("솔라나 주소", "Solana address")}
        spellCheck={false}
        autoCapitalize="off"
        className={cn(inputBase, "min-w-0 font-mono text-sm")}
      />
      {(activeMatches.length > 0 || activeUnreadable) && (
        <SimilarAddressAlert
          input={trimmedAddr}
          matches={activeMatches}
          unreadable={activeUnreadable}
          showUnreadable
          inputLabel={t("등록할 주소", "To add")}
          confirmed={similarConfirmed}
          onConfirmedChange={setSimilarConfirmed}
        />
      )}
      <div className="grid grid-cols-2 gap-2">
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={onEnter}
          placeholder={t("별칭 (선택)", "Label (optional)")}
          aria-label={t("별칭", "Label")}
          maxLength={LABEL_MAX}
          className={labelInput}
        />
        <input
          value={company}
          onChange={(e) => setCompany(e.target.value)}
          onKeyDown={onEnter}
          list={companyListId}
          placeholder={t("회사 (선택)", "Company (optional)")}
          aria-label={t("회사", "Company")}
          maxLength={LABEL_MAX}
          className={labelInput}
        />
      </div>
      <div className="flex items-center justify-between gap-3">
        <span className="flex items-center gap-2 text-sm text-[var(--color-ink-500)]">
          <Switch checked={auto} onToggle={() => setAuto((v) => !v)} label={autoLabel} />
          {autoLabel}
        </span>
        <button
          type="button"
          onClick={() => void add()}
          disabled={!trimmedAddr || busy || !ready || (activeMatches.length > 0 && !similarConfirmed)}
          className="shrink-0 px-3 text-sm text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] disabled:text-[var(--color-ink-300)] hover:underline"
        >
          {t("추가", "Add")}
        </button>
      </div>
      {err && <p className="text-sm text-[var(--color-danger)] break-all">{err}</p>}
    </div>
  );
}

/** 거래처 주소록 — 한 줄(«아직 없습니다» / «N개 · 자동 승인 M개»)을 누르면 아래로 펼쳐진다.
 *  안에서 고치는 것은 즉시 저장된다. «승인 시 자동 추가» 옵션은 다른 토글처럼 «저장하기» 로 적용된다. */
export function ContactBook({
  book,
  chainId,
  trustedOnly,
  autoLearn,
  onToggleAutoLearn,
  locked = false,
}: {
  book: Contacts;
  chainId?: number;
  /** 주소별 자동 승인 스위치가 뜻이 있나 — «화이트리스트 자율 결제» 가 꺼져 있으면 스위치가 아무것도 가르지 않아 알린다. */
  trustedOnly: boolean;
  autoLearn: boolean;
  onToggleAutoLearn: () => void;
  /** 폼의 네트워크가 저장된 네트워크와 다르다 — 목록은 저장된 쪽 것이라 고치기를 막는다. */
  locked?: boolean;
}) {
  const [open, setOpen] = useState(false);
  // 접어 둔 회사 묶음 — 기본은 모두 펼침.
  const [folded, setFolded] = useState<ReadonlySet<string>>(new Set());
  const companyListId = useId();
  const { list, error } = book;
  const groups = useMemo(() => byCompany(list ?? []), [list]);
  const companies = groups.map((g) => g.company).filter(Boolean);
  const autoCount = list?.filter((c) => c.auto).length ?? 0;

  // 읽기 실패가 먼저다 — 화이트리스트 파일을 못 읽으면 모든 줄이 «꺼짐» 으로 보이므로 접힌 줄에서도 알린다.
  const summary = error
    ? t("읽기 실패", "Read failed")
    : list === null
      ? t("불러오는 중…", "Loading…")
      : list.length === 0
        ? t("아직 없습니다", "None yet")
        : t(`${list.length}개 · 자동 승인 ${autoCount}개`, `${list.length} ${list.length === 1 ? "address" : "addresses"} · ${autoCount} auto-approved`);

  const fold = (company: string) =>
    setFolded((prev) => {
      const next = new Set(prev);
      if (!next.delete(company)) next.add(company);
      return next;
    });

  const rows = (items: Contact[]) => (
    <ul className="space-y-0.5">
      {items.map((c) => (
        <ContactRow
          key={c.addr}
          c={c}
          companyListId={companyListId}
          onSave={(name, company) => book.save({ addr: c.addr, name, company })}
          onAuto={(on) => book.setAuto(c.addr, on)}
          onRemove={() => book.remove(c.addr)}
        />
      ))}
    </ul>
  );
  const autoLearnLabel = t("결제 승인 시 자동으로 화이트리스트에 추가", "Add to the whitelist automatically when I approve a payment");

  return (
    <RowGroup>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        className="w-full flex items-center justify-between px-4 py-3.5 text-left"
      >
        <span className="text-md">{t("거래처 주소록", "Address book")}</span>
        <span className="flex items-center gap-1.5 text-sm text-[var(--color-ink-300)]">
          {summary}
          <ChevronDown size={14} className={cn("transition-transform duration-[var(--duration-base)]", open && "rotate-180")} />
        </span>
      </button>
      {open && (
        <div className="px-4 pb-4 win:pt-0">
          <p className="mb-3 text-sm leading-snug text-[var(--color-ink-500)]">
            {t(
              "자주 보내는 주소에 별칭과 회사를 붙여 관리합니다. 자동 승인을 켠 주소(화이트리스트)로는 자율 결제가 비밀번호 없이 승인됩니다.",
              "Keep the addresses you pay often, with a label and a company. Autopay to an address with auto-approve on (your whitelist) is approved without your password.",
            )}
          </p>
          {!trustedOnly && (
            <p className="mb-3 text-sm leading-snug text-[var(--color-danger)]">
              {t(
                "«화이트리스트 자율 결제» 가 꺼져 있으면 자동 승인을 꺼 둔 주소로도 자율 결제가 승인됩니다.",
                "While “Whitelist autopay” is off, autopay is approved even for addresses with auto-approve off.",
              )}
            </p>
          )}
          {locked && (
            <p className="mb-3 text-sm text-[var(--color-ink-500)]">
              {t("네트워크를 저장한 뒤 바꿀 수 있습니다.", "Save the network first, then edit the list.")}
            </p>
          )}
          {error && (
            <div className="mb-3 flex items-center justify-between gap-2 text-sm text-[var(--color-danger)]">
              <span className="break-all">{error}</span>
              <button type="button" onClick={book.reload} className="shrink-0 underline underline-offset-2">
                {t("다시 읽기", "Retry")}
              </button>
            </div>
          )}
          <fieldset disabled={locked} className={cn("border-0 p-0 m-0 min-w-0", locked && "opacity-40")}>
            {list && list.length > 0 && (
              <div className="-mx-2 mb-3">
                {companies.length === 0 ? (
                  rows(list)
                ) : (
                  <ul>
                    {groups.map((g) => (
                      <CompanyHeader
                        key={g.company}
                        company={g.company}
                        count={g.items.length}
                        open={!folded.has(g.company)}
                        onToggle={() => fold(g.company)}
                        onRename={(to) => book.renameCompany(g.company, to)}
                      >
                        {rows(g.items)}
                      </CompanyHeader>
                    ))}
                  </ul>
                )}
              </div>
            )}
            <datalist id={companyListId}>
              {companies.map((c) => (
                <option key={c} value={c} />
              ))}
            </datalist>
            <AddContact
              companyListId={companyListId}
              chainId={chainId}
              disabled={locked || !open}
              ready={list !== null}
              exists={(a) => !!list?.some((c) => c.addr === a)}
              onAdd={book.save}
            />
          </fieldset>
          <div className="mt-4 flex items-center justify-between">
            <div className="min-w-0 pr-3">
              <p className="text-md">{autoLearnLabel}</p>
              <p className="mt-0.5 text-sm leading-snug text-[var(--color-ink-300)]">
                {t("주소록에 없는 주소만 추가합니다.", "Only adds addresses that aren't in your address book yet.")}
              </p>
            </div>
            <Switch checked={autoLearn} onToggle={onToggleAutoLearn} label={autoLearnLabel} />
          </div>
        </div>
      )}
    </RowGroup>
  );
}
