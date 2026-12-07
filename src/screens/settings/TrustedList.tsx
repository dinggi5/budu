// 설정 «화이트리스트» 목록 — 펼쳐서 주소를 넣고 뺀다.

import { useState } from "react";
import { ChevronDown, Trash2 } from "lucide-react";
import { cn } from "@/lib/cn";
import { shortenAddress } from "@/lib/format";
import { inputBase, Switch } from "@/components/ui";
import { LookalikeNotice, useLookalikeGate } from "@/components/LookalikeNotice";
import { Addr } from "@/components/win";
import { t } from "@/lib/i18n";
import { RowGroup } from "./Section";

/** 화이트리스트 — 한 줄(«아직 없어요» / «N개»)을 누르면 아래로 목록이 펼쳐진다(결제 내역 줄 펼치기와 같은 방식).
 *  안에서 주소를 직접 넣고 뺀다(즉시 저장). 자동 학습 옵션은 다른 토글처럼 «저장하기» 로 적용된다. */
export function TrustedList({
  addrs,
  loadError = null,
  onRetry,
  onAdd,
  onRevoke,
  autoLearn,
  onToggleAutoLearn,
  locked = false,
}: {
  addrs: string[] | null;
  loadError?: string | null;
  onRetry?: () => void;
  onAdd: (addr: string) => Promise<string | null>;
  onRevoke: (addr: string) => Promise<string | null>;
  autoLearn: boolean;
  onToggleAutoLearn: () => void;
  /** 폼의 네트워크가 저장된 네트워크와 다르다 — 목록은 저장된 쪽 것이라 넣고 빼기를 막는다. */
  locked?: boolean;
}) {
  const [open, setOpen] = useState(false);
  // 빼기는 실수 방지로 행별 2단계 확인.
  const [confirming, setConfirming] = useState<string | null>(null);
  const [revoking, setRevoking] = useState(false);
  const [draft, setDraft] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  const gate = useLookalikeGate();

  async function add() {
    if (!draft.trim() || adding) return;
    setAdding(true);
    // 아는 주소와 닮은 다른 주소면 한 번 멈춘다 — 아래 비교를 보고 다시 눌러야 들어간다.
    if (!(await gate.pass(draft))) {
      setAdding(false);
      setErr(t("아래 비교를 확인하십시오. 맞는 주소면 «추가» 를 한 번 더 누르십시오.", "Check the comparison below. If the address is right, press Add again."));
      return;
    }
    const e = await onAdd(draft);
    setAdding(false);
    setErr(e);
    if (!e) {
      setDraft("");
      gate.reset();
    }
  }

  async function revoke(addr: string) {
    if (revoking) return;
    setRevoking(true);
    setErr(null);
    const e = await onRevoke(addr);
    setRevoking(false);
    if (e) {
      setErr(e);
    } else {
      setConfirming(null);
    }
  }

  const summary = loadError
    ? t("읽기 실패", "Read failed")
    : addrs === null
      ? t("불러오는 중…", "Loading…")
      : addrs.length === 0
        ? t("아직 없습니다", "None yet")
        : t(`${addrs.length}개`, `${addrs.length}`);

  return (
    <RowGroup>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        className="w-full flex items-center justify-between px-4 py-3.5 text-left"
      >
        <span className="text-md">{t("화이트리스트", "Whitelist")}</span>
        <span className="flex items-center gap-1.5 text-sm text-[var(--color-ink-300)]">
          {summary}
          <ChevronDown size={14} className={cn("transition-transform duration-[var(--duration-base)]", open && "rotate-180")} />
        </span>
      </button>
      {open && (
        <div className="px-4 pb-4 win:pt-0">
          {locked && (
            <p className="mb-3 text-sm text-[var(--color-ink-500)]">
              {t("네트워크를 저장한 뒤 바꿀 수 있습니다.", "Save the network first, then edit the list.")}
            </p>
          )}
          {loadError && (
            <div className="mb-3 flex items-center justify-between gap-2 text-sm text-[var(--color-danger)]">
              <span className="break-all">
                {t("화이트리스트를 읽지 못했습니다: ", "Couldn't read whitelist: ")}
                {loadError}
              </span>
              {onRetry && (
                <button type="button" onClick={onRetry} className="shrink-0 underline underline-offset-2">
                  {t("다시 읽기", "Retry")}
                </button>
              )}
            </div>
          )}
          <fieldset disabled={locked} className={cn("border-0 p-0 m-0 min-w-0", locked && "opacity-40")}>
          {addrs && addrs.length > 0 && (
            <ul className="-mx-2 mb-3 space-y-0.5">
              {addrs.map((addr) => (
                <li key={addr} className="flex items-start justify-between gap-2 rounded-lg px-2 py-1">
                  <Addr value={addr} className="text-[var(--color-ink-500)]" />
                  {confirming === addr ? (
                    <span className="flex items-center gap-2 shrink-0 text-sm">
                      <button
                        type="button"
                        disabled={revoking}
                        onClick={() => void revoke(addr)}
                        className="font-semibold text-[var(--color-danger)] hover:underline disabled:opacity-50"
                      >
                        {t("빼기", "Remove")}
                      </button>
                      <button type="button" disabled={revoking} onClick={() => setConfirming(null)} className="text-[var(--color-ink-300)] hover:underline disabled:opacity-50">
                        {t("취소", "Cancel")}
                      </button>
                    </span>
                  ) : (
                    <button
                      type="button"
                      onClick={() => setConfirming(addr)}
                      aria-label={t(`${shortenAddress(addr)} 빼기`, `Remove ${shortenAddress(addr)}`)}
                      className="shrink-0 p-1 rounded-md text-[var(--color-ink-300)] hover:text-[var(--color-danger)] transition-colors"
                    >
                      <Trash2 size={13} />
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <div className="flex gap-2">
            <input
              value={draft}
              onChange={(e) => {
                setDraft(e.target.value);
                setErr(null);
                gate.reset();
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.repeat) {
                  e.preventDefault();
                  void add();
                }
              }}
              placeholder={t("솔라나 주소", "Solana address")}
              spellCheck={false}
              autoCapitalize="off"
              className={cn(inputBase, "flex-1 min-w-0 font-mono text-sm")}
            />
            <button
              type="button"
              onClick={() => void add()}
              disabled={!draft.trim() || adding}
              className="shrink-0 px-3 text-sm text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] disabled:text-[var(--color-ink-300)] hover:underline"
            >
              {t("추가", "Add")}
            </button>
          </div>
          {err && <p className="mt-1.5 text-sm text-[var(--color-danger)]">{err}</p>}
          <LookalikeNotice addr={draft} stop={gate.stop} className="mt-2" />
          </fieldset>
          <div className="mt-3 flex items-center justify-between">
            <p className="text-md pr-3">
              {t("결제 승인 시 자동으로 화이트리스트에 추가", "Add to the whitelist automatically when I approve a payment")}
            </p>
            <Switch
              checked={autoLearn}
              onToggle={onToggleAutoLearn}
              label={t("결제 승인 시 자동으로 화이트리스트에 추가", "Add to the whitelist automatically when I approve a payment")}
            />
          </div>
        </div>
      )}
    </RowGroup>
  );
}
