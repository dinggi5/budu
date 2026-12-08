// 디렉터리 공급사 상세 화면 — 단가·도메인 확인·Pay-on-Success·자동 승인 허용·수수료 안내.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy, Globe, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import {
  providerBaseUrlForChain,
  providerPayToForChain,
  type DirectoryDomainCheck,
  type DirectoryProvider,
} from "@/data/directory";
import { billingLabel, domainCheckMessage, freshLabel, isZeroUsdc } from "@/lib/directory";
import { cn } from "@/lib/cn";
import { explorerAddrUrl, useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";
import type { SimilarCheck, SimilarMatch } from "@/lib/types";
import type { Contacts } from "@/lib/useContacts";
import { SimilarAddressAlert } from "@/components/SimilarAddressAlert";
import { inputBase, primaryBtn, secondaryBtn } from "@/components/ui";
import { Addr, Eyebrow, GhostButton, PageTitle, Tag, ink, inkSoft, muted, sunken } from "@/components/win";

type SimilarState = { chainId: number; addr: string; matches: SimilarMatch[]; unreadable: boolean };
type DomainState = { key: string; result: DirectoryDomainCheck };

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
  const visibleBaseUrl = providerBaseUrlForChain(provider, chain.id);
  const visibleOrgDomain = provider.builtin && chain.testnet ? "" : (provider.org_domain ?? "").trim();
  const domainKey = `${provider.id}|${chain.id}|${visibleOrgDomain}|${activeAddr}`;

  const [busy, setBusy] = useState(false);
  const [removeBusy, setRemoveBusy] = useState(false);
  const [actionErr, setActionErr] = useState<string | null>(null);
  const [similar, setSimilar] = useState<SimilarState | null>(null);
  const [similarConfirmed, setSimilarConfirmed] = useState(false);
  const [domainBusy, setDomainBusy] = useState(false);
  const [domainState, setDomainState] = useState<DomainState | null>(null);
  const domainSeq = useRef(0);

  useEffect(() => {
    setCustomAddr("");
    setActionErr(null);
    setSimilar(null);
    setSimilarConfirmed(false);
  }, [provider.id, chain.id]);

  // 도메인·주소·공급사·체인이 바뀌면 진행 중이던 이전 도메인 검증 응답을 무효화한다.
  useEffect(() => {
    domainSeq.current += 1;
    setDomainBusy(false);
    setDomainState(null);
  }, [domainKey]);

  const contactsReady = contacts.list !== null && contacts.chainId === chain.id && !contacts.error;
  const matchedContact = contactsReady ? (contacts.list ?? []).find((c) => c.addr === activeAddr) : undefined;
  const isAllowed = Boolean(matchedContact?.auto);
  const activeDomainCheck = domainState?.key === domainKey ? domainState.result : null;
  const activeSimilar = similar && similar.chainId === chain.id && similar.addr === activeAddr ? similar : null;
  const displayName = t(provider.name, provider.name_en || provider.name);
  const portName = t(provider.port_label, provider.port_label_en || provider.port_label);

  async function runSimilarCheck(targetAddr: string, targetChainId: number): Promise<SimilarState> {
    try {
      const res = await invoke<SimilarCheck>("check_similar_address", {
        address: targetAddr,
        chainId: targetChainId,
        account: null,
      });
      return { chainId: targetChainId, addr: targetAddr, matches: res.matches, unreadable: res.unreadable };
    } catch {
      return { chainId: targetChainId, addr: targetAddr, matches: [], unreadable: true };
    }
  }

  async function recheckSimilar() {
    if (!activeAddr || busy) return;
    setActionErr(null);
    setBusy(true);
    const checked = await runSimilarCheck(activeAddr, chain.id);
    setBusy(false);
    setSimilarConfirmed(false);
    setSimilar(checked.matches.length > 0 || checked.unreadable ? checked : null);
  }

  async function toggleAllow() {
    if (!activeAddr || busy || !contactsReady) return;
    const clickedChainId = chain.id;
    setActionErr(null);
    if (isAllowed) {
      setBusy(true);
      const err = await contacts.setAuto(activeAddr, false, clickedChainId);
      setBusy(false);
      if (err) setActionErr(err);
      return;
    }

    // B17 유사 주소 검사: 미검사 상태이거나 이전 읽기가 실패(unreadable)했으면 매번 다시 검사한다(절대 우회 저장 금지).
    const verifiedMatch =
      activeSimilar !== null && !activeSimilar.unreadable && activeSimilar.matches.length > 0 && similarConfirmed;
    if (!verifiedMatch) {
      if (activeSimilar && !activeSimilar.unreadable && activeSimilar.matches.length > 0 && !similarConfirmed) {
        return;
      }
      setBusy(true);
      const checked = await runSimilarCheck(activeAddr, clickedChainId);
      setBusy(false);
      if (checked.unreadable || checked.matches.length > 0) {
        setSimilar(checked);
        setSimilarConfirmed(false);
        return;
      }
      setSimilar(null);
    }

    setBusy(true);
    // 이미 등록된 거래처는 기존 별칭·회사명을 보존하고 자동 승인만 켠다.
    const err = matchedContact
      ? await contacts.setAuto(activeAddr, true, clickedChainId)
      : await contacts.save(
          {
            addr: activeAddr,
            name: displayName,
            company: provider.operator || portName,
            auto: true,
          },
          clickedChainId,
        );
    setBusy(false);
    if (err) {
      setActionErr(err);
    } else {
      setSimilar(null);
      setSimilarConfirmed(false);
    }
  }

  async function checkDomain() {
    if (!visibleOrgDomain || !activeAddr || domainBusy) return;
    const reqKey = domainKey;
    const seq = ++domainSeq.current;
    setDomainBusy(true);
    try {
      const result = await onVerifyDomain(visibleOrgDomain, activeAddr);
      if (domainSeq.current === seq) setDomainState({ key: reqKey, result });
    } catch {
      if (domainSeq.current === seq) setDomainState({ key: reqKey, result: { state: "unreachable", name: "" } });
    } finally {
      if (domainSeq.current === seq) setDomainBusy(false);
    }
  }

  async function handleRemove() {
    if (!onRemove || removeBusy || busy) return;
    setActionErr(null);
    setRemoveBusy(true);
    try {
      const err = await onRemove(provider.id);
      if (err) setActionErr(err);
    } catch (e) {
      setActionErr(String(e));
    } finally {
      setRemoveBusy(false);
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
            <GhostButton onClick={() => void handleRemove()} disabled={removeBusy || busy}>
              <Trash2 size={13} />
              {removeBusy ? t("제거 중…", "Removing…") : t("제거", "Remove")}
            </GhostButton>
          ) : undefined
        }
      />

      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        {provider.pay_on_success && (
          <Tag tone={provider.builtin ? "ok" : "idle"}>
            <ShieldCheck size={11} />
            {provider.builtin
              ? t("성공 후 정산 (실패 시 0원)", "Pay-on-Success (0 on failure)")
              : t("공급사 신고 · 성공 후 정산", "Provider-declared Pay-on-Success")}
          </Tag>
        )}
        {visibleOrgDomain && (
          <Tag tone={activeDomainCheck?.state === "ok" ? "ok" : "idle"}>
            <Globe size={11} />
            {activeDomainCheck?.state === "ok"
              ? t(`도메인 확인됨 · ${visibleOrgDomain}`, `Domain verified · ${visibleOrgDomain}`)
              : t(`도메인 · ${visibleOrgDomain}`, `Domain · ${visibleOrgDomain}`)}
          </Tag>
        )}
        {isAllowed && <Tag tone="accent">{t("자동 승인 허용됨", "Auto-approve allowed")}</Tag>}
      </div>

      {/* 수취 주소 + 자동 승인 허용·해제 */}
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
            {visibleOrgDomain && activeAddr && (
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
              disabled={busy || removeBusy || !activeAddr || !contactsReady || Boolean(activeSimilar?.unreadable)}
              title={
                isAllowed
                  ? t("이 공급사를 한도 내 자동 결제 허용 목록에서 뺍니다.", "Remove this provider from your auto-approve list.")
                  : t("이 공급사를 한도 내 자동 결제 허용 목록에 추가합니다.", "Add this provider to your auto-approve list within your limits.")
              }
              className={cn(isAllowed ? secondaryBtn : primaryBtn, "w-auto h-9 px-4 text-sm font-semibold")}
            >
              {busy ? t("처리 중…", "Working…") : isAllowed ? t("자동 승인 해제", "Disable auto-approve") : t("자동 승인 허용", "Allow auto-approve")}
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

        {activeSimilar && (
          <div className="mt-3 space-y-2">
            <SimilarAddressAlert
              input={activeAddr}
              matches={activeSimilar.matches}
              unreadable={activeSimilar.unreadable}
              showUnreadable
              confirmed={similarConfirmed}
              onConfirmedChange={setSimilarConfirmed}
            />
            {activeSimilar.unreadable && (
              <button type="button" onClick={() => void recheckSimilar()} disabled={busy} className={cn(secondaryBtn, "h-8 px-3 text-sm")}>
                <RefreshCw size={12} />
                {t("유사 주소 다시 검사", "Check address again")}
              </button>
            )}
          </div>
        )}

        {activeDomainCheck && (
          <p className={cn("mt-2.5 text-sm", activeDomainCheck.state === "ok" ? "text-[var(--color-ok)]" : "text-[var(--color-danger)]")}>
            {domainCheckMessage(activeDomainCheck)}
          </p>
        )}
        {contacts.error && (
          <p className="mt-2.5 text-sm text-[var(--color-danger)] break-words">
            {t("거래처 주소록을 읽지 못해 자동 승인 상태를 바꿀 수 없습니다: ", "Couldn't read address book, so auto-approve changes are paused: ")}
            {contacts.error}
          </p>
        )}
        {actionErr && <p className="mt-2.5 text-sm text-[var(--color-danger)] break-words">{actionErr}</p>}

        <div className="mt-3 flex flex-wrap items-center justify-between gap-2 text-sm">
          {visibleBaseUrl ? (
            <>
              <span className={cn("font-mono truncate", muted)} title={visibleBaseUrl}>
                {visibleBaseUrl}
              </span>
              <button
                type="button"
                onClick={() => copy(visibleBaseUrl)}
                className={cn("inline-flex items-center gap-1 text-sm hover:underline", inkSoft)}
              >
                {copied && copiedText === visibleBaseUrl ? (
                  <Check size={12} className="text-[var(--color-ok)]" />
                ) : (
                  <Copy size={12} />
                )}
                {copied && copiedText === visibleBaseUrl ? t("주소 복사됨", "Address copied") : t("서버 주소 복사", "Copy server URL")}
              </button>
            </>
          ) : (
            <span className={muted}>
              {t("로컬 데브넷 주소 — 메인넷에서는 운영 중인 HTTPS 게이트웨이 URL 을 사용하세요.", "Local devnet URL — use your HTTPS gateway URL on mainnet.")}
            </span>
          )}
        </div>
      </div>

      {/* 제공 API 목록 (행 구분선 없이 여백·배경으로 구분) */}
      <Eyebrow className="mt-8 mb-2">
        {provider.builtin
          ? t("제공 데이터 및 기준 단가", "Available data & reference prices")
          : t("공급사 신고 데이터 및 단가 (실제 결제 시 최종 금액 확인)", "Provider-reported data & prices (final amount confirmed on payment)")}
      </Eyebrow>
      <ul className="flex flex-col gap-1.5">
        {provider.endpoints.map((ep) => (
          <li
            key={ep.path}
            className="rounded-[10px] px-3.5 py-2.5 bg-[var(--color-ivory-200)]/60 dark:bg-[var(--color-night-800)]/70 flex items-center justify-between gap-4"
          >
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <span className={cn("text-md font-semibold", ink)}>{t(ep.title, ep.title_en || ep.title)}</span>
                <span className={cn("font-mono text-sm", muted)}>{ep.path}</span>
              </div>
              <div className={cn("mt-0.5 flex flex-wrap items-center gap-x-2.5 gap-y-0.5 text-sm", muted)}>
                <span>{billingLabel(ep.billing_mode, ep.price_usdc)}</span>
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
            <span className={cn("shrink-0 text-md font-semibold num", ink)}>
              {isZeroUsdc(ep.price_usdc) ? t("무료", "Free") : `${ep.price_usdc} USDC`}
            </span>
          </li>
        ))}
      </ul>

      {/* 투명한 수수료·민간 데이터 파트너 중계 안내 */}
      <div className={cn("mt-8 rounded-[var(--radius-card)] p-4 space-y-1.5 text-sm leading-relaxed", sunken)}>
        <div className={cn("font-semibold", ink)}>{t("수수료 및 민간 데이터 파트너 중계 안내", "Fees & private data partner mediation")}</div>
        <p className={muted}>
          {t(
            "부두 지갑의 구매자 추가 수수료는 0원이며, 외부 공급사를 로컬 등록 파일(JSON)로 목록에 추가하는 것도 무료입니다(부두 게이트웨이를 거치지 않고 직접 연결하는 공급사에는 부두 중계 수수료가 붙지 않습니다). 실제 청구 금액과 조건은 결제 시 지갑이 한도와 사전 확인으로 다시 검증합니다.",
            "Budu charges 0 extra buyer fees, and adding external providers locally via JSON is free (direct calls outside Budu gateways incur no Budu mediation fee). Final price and terms are always verified against your limits and pre-sign check on each x402 request.",
          )}
        </p>
        <p className={muted}>
          {t(
            "부두 x402 게이트웨이를 통한 민간 데이터 파트너 중계 연동은 초기 연동비가 무료이며, 거래가 성사될 때만 기본 10%(파트너별 예외율 가능) 수수료가 적용됩니다. 회사 도메인(/.well-known/budu.json) 인증 시 첫 100 USDC 거래(최대 90일)까지 수수료 0%가 적용됩니다.",
            "Onboarding private data APIs through the Budu x402 gateway has no upfront setup fee. A default 10% mediation fee (with optional partner overrides) applies only to settled calls; domain-verified partners (/.well-known/budu.json) get 0% fees on their first 100 USDC (up to 90 days).",
          )}
        </p>
      </div>
    </div>
  );
}
