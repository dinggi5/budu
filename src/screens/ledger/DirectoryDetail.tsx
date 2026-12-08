// 디렉터리 공급사 상세 화면 — 단가·도메인 확인·Pay-on-Success·원클릭 화이트리스트 허용·수수료 안내.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy, Globe, ShieldCheck, Trash2 } from "lucide-react";
import {
  providerPayToForChain,
  type BillingMode,
  type DirectoryDomainCheck,
  type DirectoryProvider,
} from "@/data/directory";
import { cn } from "@/lib/cn";
import { explorerAddrUrl, useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";
import type { SimilarCheck, SimilarMatch } from "@/lib/types";
import type { Contacts } from "@/lib/useContacts";
import { SimilarAddressAlert } from "@/components/SimilarAddressAlert";
import { inputBase, primaryBtn, secondaryBtn } from "@/components/ui";
import { Addr, Eyebrow, GhostButton, PageTitle, Tag, ink, inkSoft, muted, sunken } from "@/components/win";

function freshLabel(secs: number): string {
  if (!secs) return t("실시간", "Live");
  if (secs >= 3600) {
    const h = Math.round(secs / 3600);
    return t(`${h}시간 캐시`, `${h}h cache`);
  }
  const m = Math.max(1, Math.round(secs / 60));
  return t(`${m}분 캐시`, `${m}m cache`);
}

function billingLabel(mode: BillingMode): string {
  if (mode === "public_raw_free") return t("공공 원본 · 수수료 0%", "Public raw · 0% fee");
  if (mode === "processed_brief") return t("가공 브리핑", "Processed brief");
  return t("민간 파트너 API", "Partner API");
}

function domainCheckMessage(c: DirectoryDomainCheck): string {
  const map: Record<string, string> = {
    ok: t(`확인됨 — «${c.name}» 도메인 파일에 이 주소가 등록되어 있습니다.`, `Verified — «${c.name}» lists this address.`),
    redirect: t("도메인 주소가 리다이렉트되어 확인하지 못했습니다.", "Redirect blocked during verification."),
    missing: t("해당 도메인에 /.well-known/budu.json 파일이 없습니다.", "No /.well-known/budu.json found on that domain."),
    format: t("도메인 인증 파일 형식이 올바르지 않습니다.", "Domain file format is invalid."),
    wallet: t("도메인 파일에 이 공급사의 현재 수취 주소가 없습니다.", "This payout address is not listed in the domain file."),
    unreachable: t("도메인에 연결하지 못했습니다.", "Couldn't reach the domain."),
  };
  return map[c.state] ?? c.state;
}

export function DirectoryDetail({
  provider,
  contacts,
  onVerifyDomain,
  onRemove,
}: {
  provider: DirectoryProvider;
  contacts: Contacts;
  onVerifyDomain: (domain: string, wallet: string) => Promise<DirectoryDomainCheck>;
  onRemove?: (id: string) => Promise<string | null>;
}) {
  const chain = useChain();
  const [copied, copy, copiedText] = useCopy();
  const defaultAddr = providerPayToForChain(provider, chain.id);
  const [customAddr, setCustomAddr] = useState("");
  const activeAddr = (customAddr.trim() || defaultAddr).trim();

  const [busy, setBusy] = useState(false);
  const [actionErr, setActionErr] = useState<string | null>(null);
  const [similar, setSimilar] = useState<{ addr: string; matches: SimilarMatch[]; unreadable: boolean } | null>(null);
  const [similarConfirmed, setSimilarConfirmed] = useState(false);
  const [domainBusy, setDomainBusy] = useState(false);
  const [domainCheck, setDomainCheck] = useState<DirectoryDomainCheck | null>(null);

  useEffect(() => {
    setCustomAddr("");
    setActionErr(null);
    setSimilar(null);
    setSimilarConfirmed(false);
    setDomainCheck(null);
  }, [provider.id, chain.id]);

  const matchedContact = (contacts.list ?? []).find((c) => c.addr === activeAddr);
  const isAllowed = Boolean(matchedContact?.auto);
  const displayName = t(provider.name, provider.name_en || provider.name);
  const portName = t(provider.port_label, provider.port_label_en || provider.port_label);

  async function toggleAllow() {
    if (!activeAddr || busy) return;
    setActionErr(null);
    if (isAllowed) {
      setBusy(true);
      const err = await contacts.setAuto(activeAddr, false);
      setBusy(false);
      if (err) setActionErr(err);
      return;
    }

    // 허용 전 유사 주소 검사(B17) — 경고가 있으면 사용자 확인 체크 후 진행.
    if ((!similar || similar.addr !== activeAddr) && !similarConfirmed) {
      setBusy(true);
      try {
        const res = await invoke<SimilarCheck>("check_similar_address", {
          address: activeAddr,
          chainId: chain.id,
          account: null,
        });
        if (res.matches.length > 0 || res.unreadable) {
          setSimilar({ addr: activeAddr, matches: res.matches, unreadable: res.unreadable });
          setBusy(false);
          return;
        }
      } catch {
        setSimilar({ addr: activeAddr, matches: [], unreadable: true });
        setBusy(false);
        return;
      }
      setBusy(false);
    }

    if (similar && similar.addr === activeAddr && similar.matches.length > 0 && !similarConfirmed) return;

    setBusy(true);
    const err = await contacts.save({
      addr: activeAddr,
      name: displayName,
      company: provider.operator || portName,
      auto: true,
    });
    setBusy(false);
    if (err) {
      setActionErr(err);
    } else {
      setSimilar(null);
      setSimilarConfirmed(false);
    }
  }

  async function checkDomain() {
    if (!provider.org_domain || !activeAddr || domainBusy) return;
    setDomainBusy(true);
    try {
      setDomainCheck(await onVerifyDomain(provider.org_domain, activeAddr));
    } catch {
      setDomainCheck({ state: "unreachable", name: "" });
    } finally {
      setDomainBusy(false);
    }
  }

  return (
    <div>
      <Eyebrow className="mb-1">
        {portName} · {provider.port_code}
      </Eyebrow>
      <PageTitle
        title={displayName}
        sub={
          provider.operator
            ? t(`운영 · ${provider.operator} · ${chain.name}`, `Operator · ${provider.operator} · ${chain.name}`)
            : chain.name
        }
        aside={
          !provider.builtin && onRemove ? (
            <GhostButton onClick={() => void onRemove(provider.id)}>
              <Trash2 size={13} />
              {t("제거", "Remove")}
            </GhostButton>
          ) : undefined
        }
      />

      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        {provider.pay_on_success && (
          <Tag tone="ok">
            <ShieldCheck size={11} />
            {t("성공 후 정산 (실패 시 0원)", "Pay-on-Success (0 on failure)")}
          </Tag>
        )}
        {provider.org_domain && (
          <Tag tone={domainCheck?.state === "ok" ? "ok" : "idle"}>
            <Globe size={11} />
            {domainCheck?.state === "ok"
              ? t(`도메인 확인됨 · ${provider.org_domain}`, `Domain verified · ${provider.org_domain}`)
              : t(`도메인 · ${provider.org_domain}`, `Domain · ${provider.org_domain}`)}
          </Tag>
        )}
        {isAllowed && <Tag tone="accent">{t("화이트리스트 허용됨", "Whitelisted")}</Tag>}
      </div>

      {/* 수취 주소 + 원클릭 화이트리스트 허용·차단 */}
      <div className={cn("mt-6 rounded-[var(--radius-card)] p-4", sunken)}>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="min-w-0">
            <div className={cn("text-sm", muted)}>{t(`받는 주소 (${chain.name})`, `Payout address (${chain.name})`)}</div>
            <div className="mt-1">
              {activeAddr ? (
                <Addr value={activeAddr} explorer={explorerAddrUrl(chain, activeAddr)} className={ink} size="md" />
              ) : (
                <span className={cn("text-sm", muted)}>
                  {t("이 네트워크의 기본 주소가 없습니다. 아래에 직접 입력해 허용할 수 있습니다.", "No default address on this network. Enter one below to allow.")}
                </span>
              )}
            </div>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            {provider.org_domain && activeAddr && (
              <button
                type="button"
                onClick={() => void checkDomain()}
                disabled={domainBusy}
                className={cn(secondaryBtn, "h-9 px-3.5 text-sm")}
              >
                {domainBusy ? t("확인 중…", "Checking…") : t("도메인 확인", "Verify domain")}
              </button>
            )}
            <button
              type="button"
              onClick={() => void toggleAllow()}
              disabled={busy || !activeAddr || contacts.list === null}
              className={cn(
                isAllowed ? secondaryBtn : primaryBtn,
                "w-auto h-9 px-4 text-sm font-semibold",
              )}
            >
              {busy
                ? t("처리 중…", "Working…")
                : isAllowed
                  ? t("허용 해제", "Remove from whitelist")
                  : t("원클릭 허용", "Allow in one click")}
            </button>
          </div>
        </div>

        {/* 데브넷 로컬 자체 호스팅 주소 오버라이드 */}
        {(!defaultAddr || chain.testnet) && (
          <div className="mt-3">
            <input
              value={customAddr}
              onChange={(e) => {
                setCustomAddr(e.target.value);
                setSimilar(null);
                setSimilarConfirmed(false);
                setDomainCheck(null);
              }}
              placeholder={
                defaultAddr
                  ? t("로컬 실행 중인 다른 판매자 주소로 허용하려면 입력 (선택)", "Optional: override with your local seller address")
                  : t("이 네트워크의 공급사 솔라나 주소 입력", "Enter provider Solana address for this network")
              }
              aria-label={t("공급사 수취 주소 직접 입력", "Custom provider address")}
              spellCheck={false}
              className={cn(inputBase, "h-9 text-sm font-mono")}
            />
          </div>
        )}

        {similar && similar.addr === activeAddr && (
          <div className="mt-3">
            <SimilarAddressAlert
              input={activeAddr}
              matches={similar.matches}
              unreadable={similar.unreadable}
              showUnreadable
              confirmed={similarConfirmed}
              onConfirmedChange={setSimilarConfirmed}
            />
          </div>
        )}

        {domainCheck && (
          <p className={cn("mt-2.5 text-sm", domainCheck.state === "ok" ? "text-[var(--color-ok)]" : "text-[var(--color-danger)]")}>
            {domainCheckMessage(domainCheck)}
          </p>
        )}
        {actionErr && <p className="mt-2.5 text-sm text-[var(--color-danger)] break-words">{actionErr}</p>}

        <div className="mt-3 flex flex-wrap items-center justify-between gap-2 text-sm">
          <span className={cn("font-mono truncate", muted)} title={provider.base_url}>
            {provider.base_url}
          </span>
          <button
            type="button"
            onClick={() => copy(provider.base_url)}
            className={cn("inline-flex items-center gap-1 text-sm hover:underline", inkSoft)}
          >
            {copied && copiedText === provider.base_url ? (
              <Check size={12} className="text-[var(--color-ok)]" />
            ) : (
              <Copy size={12} />
            )}
            {copied && copiedText === provider.base_url ? t("URL 복사됨", "URL copied") : t("엔드포인트 주소 복사", "Copy base URL")}
          </button>
        </div>
      </div>

      {/* 제공 API 목록 (행 구분선 없이 여백·배경으로 구분) */}
      <Eyebrow className="mt-8 mb-2">{t("제공 데이터 및 건당 단가", "Available data & per-call price")}</Eyebrow>
      <ul className="flex flex-col gap-1.5">
        {provider.endpoints.map((ep) => (
          <li
            key={ep.path}
            className="rounded-[10px] px-3.5 py-2.5 bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-800)]/70 flex items-center justify-between gap-4"
          >
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <span className={cn("text-md font-semibold", ink)}>{t(ep.title, ep.title_en || ep.title)}</span>
                <span className={cn("font-mono text-sm", muted)}>{ep.path}</span>
              </div>
              <div className={cn("mt-0.5 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-sm", muted)}>
                <span>{billingLabel(ep.billing_mode)}</span>
                <span>·</span>
                <span>{freshLabel(ep.fresh_secs)}</span>
                {ep.source_label && (
                  <>
                    <span>·</span>
                    <span>{ep.source_label}</span>
                  </>
                )}
              </div>
            </div>
            <span className={cn("shrink-0 text-md font-semibold num", ink)}>{ep.price_usdc} USDC</span>
          </li>
        ))}
      </ul>

      {/* 투명한 수수료·공급사 입점 안내 */}
      <div className={cn("mt-8 rounded-[var(--radius-card)] p-4 space-y-1.5 text-sm leading-relaxed", sunken)}>
        <div className={cn("font-semibold", ink)}>{t("수수료 및 공급사 입점 안내", "Fee & provider onboarding policy")}</div>
        <p className={muted}>
          {t(
            "구매자 추가 수수료는 0원입니다. 디렉터리에 표시된 건당 단가 그대로 표준 x402로 결제됩니다.",
            "Buyers pay 0 extra fees — you pay only the listed per-call price over standard x402.",
          )}
        </p>
        <p className={muted}>
          {t(
            "공급사 입점 등록은 무료이며, 민간 API 거래가 성사될 때만 10% 수수료가 적용됩니다. 회사 도메인(/.well-known/budu.json) 인증을 완료하면 첫 100 USDC 거래(최대 3개월)까지 수수료 0%가 적용됩니다.",
            "Provider listing is free. A 10% gateway fee applies only to settled private API calls; domain-verified providers (/.well-known/budu.json) get 0% fees on their first 100 USDC (up to 3 months).",
          )}
        </p>
      </div>
    </div>
  );
}
