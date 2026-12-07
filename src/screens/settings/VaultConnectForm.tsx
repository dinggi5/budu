// 설정 «회사 금고» 연결 폼 — 기존 Squads v4 멀티시그·지출 한도 연결 + 데브넷 테스트 금고 즉시 생성.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Check, Copy, ExternalLink, Loader2, Plus, Search } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { fmtExact, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import { useCopy } from "@/lib/useCopy";
import { inputBase, PwInput } from "@/components/ui";
import {
  periodLabel,
  SOL_ADDR_RE,
  type DiscoveredSpendingLimit,
  type VaultCreateResult,
  type VaultStatusView,
} from "@/lib/vault";

export function VaultConnectForm({
  address,
  onConnected,
}: {
  address: string;
  onConnected: (view: VaultStatusView | null, expectedChainId: number) => void;
}) {
  const chain = useChain();
  const [multisig, setMultisig] = useState("");
  const [spendingLimit, setSpendingLimit] = useState("");
  const [label, setLabel] = useState("");
  const [discovering, setDiscovering] = useState(false);
  const [found, setFound] = useState<DiscoveredSpendingLimit[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  // 데브넷 테스트 금고 즉시 생성
  const [creating, setCreating] = useState(false);
  const [devLimit, setDevLimit] = useState("");
  const [devLabel, setDevLabel] = useState("");
  const [devPw, setDevPw] = useState("");
  const [devBusy, setDevBusy] = useState(false);
  const [devError, setDevError] = useState("");
  const [devNote, setDevNote] = useState("");
  const [copied, copy, copiedText] = useCopy();

  const discoverSeq = useRef(0);
  const scopeRef = useRef({ chainId: chain.id, address });
  scopeRef.current = { chainId: chain.id, address };

  useEffect(() => {
    const onVis = () => {
      if (document.hidden) setDevPw("");
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  // 네트워크나 계정이 바뀌면 진행 중 탐색을 무효화하고 비밀번호·오류를 초기화한다.
  useEffect(() => {
    discoverSeq.current += 1;
    setDiscovering(false);
    setFound(null);
    setError("");
    setDevError("");
    setDevNote("");
    setCreating(false);
    setDevPw("");
  }, [chain.id, address]);

  async function discover() {
    const ms = multisig.trim();
    if (!SOL_ADDR_RE.test(ms)) {
      setError(t("올바른 Squads 멀티시그 주소를 입력해 주세요.", "Enter a valid Squads multisig address."));
      return;
    }
    const seq = ++discoverSeq.current;
    const cid = chain.id;
    setDiscovering(true);
    setError("");
    setFound(null);
    try {
      const list = await invoke<DiscoveredSpendingLimit[]>("discover_vault_spending_limits", {
        multisig: ms,
        expectedChainId: cid,
      });
      if (discoverSeq.current !== seq || scopeRef.current.chainId !== cid) return;
      setFound(list);
      const best = list.find((x) => x.mint_matches_usdc && x.member_authorized && x.destination_allowed);
      if (best) setSpendingLimit(best.address);
    } catch (e) {
      if (discoverSeq.current === seq) setError(String(e));
    } finally {
      if (discoverSeq.current === seq) setDiscovering(false);
    }
  }

  async function connect() {
    const cid = chain.id;
    setBusy(true);
    setError("");
    try {
      const view = await invoke<VaultStatusView>("connect_vault", {
        multisig: multisig.trim(),
        spendingLimit: spendingLimit.trim(),
        label: label.trim() || null,
        expectedChainId: cid,
      });
      onConnected(view, cid);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function createDevnet() {
    if (!devPw || devBusy) return;
    const cid = chain.id;
    setDevBusy(true);
    setDevError("");
    setDevNote("");
    const password = devPw;
    setDevPw("");
    try {
      const res = await invoke<VaultCreateResult>("create_devnet_vault", {
        password,
        dailyLimitUsdc: devLimit.trim(),
        label: devLabel.trim() || null,
        expectedChainId: cid,
        expectedFrom: address,
      });
      if (res.status === "confirmed") {
        onConnected(res.view, cid);
      } else if (scopeRef.current.chainId === cid) {
        setDevNote(
          t(
            `금고 생성 트랜잭션을 보냈습니다(${shortenAddress(res.signature)}). 확정 뒤 아래 주소로 연결할 수 있습니다.`,
            `Vault creation sent (${shortenAddress(res.signature)}). Connect with these addresses once confirmed.`,
          ),
        );
        setMultisig(res.config.multisig);
        setSpendingLimit(res.config.spending_limit);
      }
    } catch (e) {
      setDevError(String(e));
    } finally {
      setDevBusy(false);
    }
  }

  const pill =
    "h-8 px-3.5 rounded-full text-sm shrink-0 inline-flex items-center gap-1.5 shadow-[inset_0_0_0_1px_var(--color-ivory-300)] dark:shadow-[inset_0_0_0_1px_var(--color-night-600)] disabled:opacity-50";

  return (
    <div className="space-y-5">
      <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-4 py-3.5 space-y-2 text-sm">
        <div className="flex items-center justify-between gap-2">
          <p className="font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
            {t("Squads 금고 만드는 법", "How to set up a Squads vault")}
          </p>
          <button
            type="button"
            onClick={() => void openUrl("https://app.squads.so")}
            className="inline-flex items-center gap-1 text-sm font-semibold text-[var(--color-ok)] hover:underline shrink-0"
          >
            {t("Squads 앱 열기", "Open Squads")}
            <ExternalLink size={12} />
          </button>
        </div>
        <ol className="list-decimal list-inside space-y-1 text-[var(--color-ink-500)] leading-relaxed">
          <li>
            {t(
              "Squads 앱(app.squads.so)에서 회사 멀티시그 금고를 만들고 USDC 를 입금합니다.",
              "Create a multisig vault in Squads (app.squads.so) and deposit USDC.",
            )}
          </li>
          <li>
            {t(
              "Squads 의 Spending Limits 메뉴에서 USDC 한도를 추가하고, 서명자(Member)에 아래 부두 지갑 주소를 넣습니다.",
              "Add a USDC Spending Limit in Squads with this Budu wallet address as the Member.",
            )}
          </li>
          <li>
            {t(
              "Squads 설정의 멀티시그 주소를 아래에 붙여 넣고 «한도 찾기» 를 누르면 바로 연결됩니다.",
              "Paste the Squads Multisig address below and click Find limits.",
            )}
          </li>
        </ol>
        {address && (
          <div className="pt-1 flex items-center justify-between gap-2">
            <span className="text-[var(--color-ink-500)]">{t("내 부두 지갑 주소", "This Budu wallet")}</span>
            <button
              type="button"
              onClick={() => void copy(address)}
              className="inline-flex items-center gap-1.5 font-mono text-sm text-[var(--color-ink-700)] dark:text-[var(--color-night-ink)] hover:underline"
            >
              <span>{shortenAddress(address)}</span>
              {copied && copiedText === address ? (
                <Check size={12} className="text-[var(--color-ok)]" />
              ) : (
                <Copy size={12} />
              )}
            </button>
          </div>
        )}
      </div>

      <div className="space-y-2.5">
        <div className="flex items-center gap-2">
          <input
            value={multisig}
            onChange={(e) => {
              discoverSeq.current += 1;
              setDiscovering(false);
              setMultisig(e.target.value);
              setFound(null);
            }}
            placeholder={t("Squads 멀티시그 주소 (Multisig PDA)", "Squads multisig address (Multisig PDA)")}
            aria-label={t("Squads 멀티시그 주소", "Squads multisig address")}
            spellCheck={false}
            autoCapitalize="off"
            className={cn(inputBase, "h-9 text-sm font-mono")}
          />
          <button type="button" onClick={() => void discover()} disabled={discovering || busy} className={pill}>
            {discovering ? <Loader2 size={13} className="animate-spin" /> : <Search size={13} />}
            {t("한도 찾기", "Find limits")}
          </button>
        </div>

        {found !== null && (
          <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] p-3 space-y-2">
            {found.length === 0 ? (
              <p className="text-sm text-[var(--color-ink-500)]">
                {t(
                  "이 멀티시그에 등록된 지출 한도(SpendingLimit)를 찾지 못했습니다.",
                  "No SpendingLimit accounts found on this multisig.",
                )}
              </p>
            ) : (
              found.map((item) => {
                const usable = item.mint_matches_usdc && item.member_authorized && item.destination_allowed;
                const selected = spendingLimit.trim() === item.address;
                return (
                  <button
                    key={item.address}
                    type="button"
                    onClick={() => setSpendingLimit(item.address)}
                    className={cn(
                      "w-full text-left rounded-lg px-3 py-2.5 transition-colors",
                      selected
                        ? "bg-[var(--color-ivory-50)] dark:bg-[var(--color-night-900)] shadow-[inset_0_0_0_1px_var(--color-ok)]"
                        : "hover:bg-[var(--color-ivory-100)] dark:hover:bg-[var(--color-night-900)]",
                    )}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-mono text-sm">{shortenAddress(item.address)}</span>
                      <span className={cn("text-sm font-semibold", usable ? "text-[var(--color-ok)]" : "text-[var(--color-danger)]")}>
                        {usable
                          ? t("사용 가능", "Ready")
                          : !item.mint_matches_usdc
                            ? t("USDC 아님", "Not USDC")
                            : !item.member_authorized
                              ? t("서명자 미등록", "Not a member")
                              : t("수취 주소 제한", "Destination restricted")}
                      </span>
                    </div>
                    {item.mint_matches_usdc && (
                      <p className="mt-1 text-sm text-[var(--color-ink-500)] num">
                        {fmtExact(item.remaining_usdc)} / {fmtExact(item.limit_usdc)} USDC · {periodLabel(item.period)}
                      </p>
                    )}
                  </button>
                );
              })
            )}
          </div>
        )}

        <input
          value={spendingLimit}
          onChange={(e) => setSpendingLimit(e.target.value)}
          placeholder={t("지출 한도 주소 (SpendingLimit PDA)", "Spending limit address (SpendingLimit PDA)")}
          aria-label={t("지출 한도 주소", "Spending limit address")}
          spellCheck={false}
          autoCapitalize="off"
          className={cn(inputBase, "h-9 text-sm font-mono")}
        />
        <input
          value={label}
          onChange={(e) => setLabel(e.target.value)}
          placeholder={t("금고 이름 (선택, 예: 부산항 운영 금고)", "Vault label (optional, e.g. Ops treasury)")}
          aria-label={t("금고 이름", "Vault label")}
          maxLength={48}
          className={cn(inputBase, "h-9 text-sm")}
        />
        {error && <p className="text-sm text-[var(--color-danger)] break-words">{error}</p>}
        <button
          type="button"
          onClick={() => void connect()}
          disabled={busy || !SOL_ADDR_RE.test(multisig.trim()) || !SOL_ADDR_RE.test(spendingLimit.trim())}
          className="h-8 px-4 rounded-full text-sm font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)] disabled:opacity-50 inline-flex items-center gap-1.5"
        >
          {busy && <Loader2 size={13} className="animate-spin" />}
          {t("금고 연결", "Connect vault")}
        </button>
      </div>

      {chain.testnet && (
        <div className="rounded-xl bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-800)] px-4 py-4 space-y-3">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <p className="text-md font-semibold">{t("데브넷 테스트 금고 만들기", "Create a Devnet test vault")}</p>
              <p className="mt-0.5 text-sm text-[var(--color-ink-500)]">
                {t(
                  "금고와 일일 USDC 지출 한도를 데브넷에 바로 생성합니다 (테스트용 1/1 서명 · 실제 다중 멀티시그는 Squads 앱에서 설정 · 데브넷 SOL 약 0.003 필요).",
                  "Deploys a vault + daily USDC spending limit on Devnet (1/1 test signer — configure multi-signer policies in the Squads app · ~0.003 Devnet SOL needed).",
                )}
              </p>
            </div>
            {!creating && (
              <button type="button" onClick={() => setCreating(true)} className={pill}>
                <Plus size={13} />
                {t("만들기", "Create")}
              </button>
            )}
          </div>

          {creating && (
            <div className="space-y-2.5 pt-1">
              <input
                value={devLimit}
                onChange={(e) => setDevLimit(e.target.value)}
                inputMode="decimal"
                placeholder={t("하루 충전 한도 (USDC, 예: 10)", "Daily top-up limit (USDC, e.g. 10)")}
                aria-label={t("하루 충전 한도", "Daily top-up limit")}
                className={cn(inputBase, "h-9 text-sm num")}
              />
              <input
                value={devLabel}
                onChange={(e) => setDevLabel(e.target.value)}
                placeholder={t("금고 이름 (선택)", "Vault label (optional)")}
                aria-label={t("테스트 금고 이름", "Test vault label")}
                maxLength={48}
                className={cn(inputBase, "h-9 text-sm")}
              />
              <PwInput
                value={devPw}
                onChange={setDevPw}
                placeholder={t("지갑 비밀번호", "Wallet password")}
                disabled={devBusy}
                onEnter={() => void createDevnet()}
              />
              {devError && <p className="text-sm text-[var(--color-danger)] break-words">{devError}</p>}
              {devNote && <p className="text-sm text-[var(--color-ink-500)] break-words">{devNote}</p>}
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={devBusy}
                  onClick={() => {
                    setCreating(false);
                    setDevPw("");
                    setDevError("");
                  }}
                  className={pill}
                >
                  {t("취소", "Cancel")}
                </button>
                <button
                  type="button"
                  disabled={devBusy || !devPw || !devLimit.trim()}
                  onClick={() => void createDevnet()}
                  className="h-8 px-4 rounded-full text-sm font-semibold bg-[var(--color-ok)] text-[var(--color-ok-fg)] disabled:opacity-50 inline-flex items-center gap-1.5"
                >
                  {devBusy && <Loader2 size={13} className="animate-spin" />}
                  {t("데브넷 금고 생성", "Create on Devnet")}
                </button>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
