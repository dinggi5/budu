// 설정 화면 — 한도·자율 결제·화이트리스트·네트워크·RPC·앱(상시 구동/자동 시작).
// 도메인별 그룹 카드 스택(토스/Apple 설정 관용구) — 길게 쌓이던 한 덩어리를 끊어 스캔 가능하게.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
import { Check, Loader2, Settings as SettingsIcon } from "lucide-react";
import { cn } from "@/lib/cn";
import { chainFromId } from "@/lib/chain";
import type { Account, NetLimits, Settings } from "@/lib/types";
import { cardBase, pageColumn, pageShell, primaryBtn, ScreenHeader, enter } from "@/components/ui";
import { isWindow } from "@/lib/win";
import { RailPage, Selectable, ink, inkSoft } from "@/components/win";
import { holdLangReload, t } from "@/lib/i18n";
import { withUnlock } from "@/lib/sealUnlock";
import { useAppToggles } from "@/lib/useAppToggles";
import { useTrustedList } from "@/lib/useTrustedList";
import { NavCtx, AboutSection, BusinessSection } from "@/screens/settings/parts";
import {
  LIMIT_KEYS,
  presetUrl,
  rpcPresets,
  SettingsFormSections,
  type BoolSettingKey,
  type LimitKey,
} from "@/screens/settings/FormSections";

/** 큰 창 왼쪽 목록의 묶음 식별자. */
type GroupId = "app" | "network" | "pay" | "notify" | "security" | "business" | "about";

export function SettingsScreen({
  current,
  accounts = [],
  businessOn = false,
  onClose,
  onSaved,
  onGuard,
  onOpenBusiness,
  initialGroup,
}: {
  current: Settings | null;
  accounts?: Account[];
  /** 비즈니스 모드 활성화 여부 — 켜지면 설정 «비즈니스 모드» 메뉴를 숨기고 왼쪽 레일 «비즈니스» 화면으로 일원화한다. */
  businessOn?: boolean;
  onClose: () => void;
  /** 저장이 끝났다 — 부모가 설정·한도를 다시 읽는다(화면은 설정에 머문다). */
  onSaved: () => void;
  /** 큰 창의 레일이 떠나도 되는지 묻는 데 쓴다 — 저장 중(busy)·저장 안 한 변경(dirty). */
  onGuard?: (g: { busy: boolean; dirty: boolean }) => void;
  /** 비즈니스 모드 화면(왼쪽 레일 «비즈니스»)으로 바로 이동. */
  onOpenBusiness?: () => void;
  /** 처음 열 묶음 — "app" = «앱», "network" = «네트워크», "business" = «비즈니스 모드». */
  initialGroup?: "app" | "network" | "business";
}) {
  const [s, setS] = useState<Settings | null>(current);
  // 폼을 채운 원본 — 저장할 때 「이 창에서 바꾼 칸」만 골라내는 기준.
  // 창이 둘이면 다른 창이 그 사이 저장했을 수 있다. 예전처럼 폼 전체를 보내면, 손대지도 않은 자율 결제·한도·
  // 네트워크가 이 창이 열릴 때의 옛 값으로 **조용히 되돌아갔다**.
  const base = useRef<Settings | null>(current);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  // 저장 안 한 폼 변경이 있는가 — 언어 전환이 창을 다시 읽어서 이 값들을 버리기 때문에 필요하다
  // (한도를 낮추거나 테스트넷으로 바꿔 두고 언어를 누르면 그 변경이 사라졌다).
  const [dirty, setDirty] = useState(false);
  // RPC 직접 입력 모드(프리셋에 없는 URL이면 처음부터 직접 입력으로). 프리셋은 체인별로 다르다.
  const [rpcCustom, setRpcCustom] = useState<boolean>(() => {
    const c = chainFromId(current?.chain_id);
    return !rpcPresets(c).some((p) => p.url === presetUrl(current?.rpc_url, c));
  });
  // 화이트리스트는 체인별 — 저장된 네트워크가 바뀌면(이 창의 저장이든 다른 창이든) 훅이 다시 읽는다.
  const savedChain = current?.chain_id;
  const { trusted, trustedError, reload: reloadTrusted, revokeTrusted, addTrusted } = useTrustedList(savedChain);
  const { autostart, autostartError, toggleAutostart, menubar, menubarError, toggleMenubar } = useAppToggles();
  // «저장됨» 을 거두는 타이머 — 언마운트 때 정리.
  const savedTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  // 이미 닫혔는지 — 저장 invoke 가 늦게 resolve 돼도(닫기를 그 사이 눌렀을 때) 늦은 상태 변경을 막는다.
  const closed = useRef(false);

  // 언마운트 시 닫힘 표시 + 타이머 정리.
  // 마운트 때 false 로 되돌린다 — 개발 모드(StrictMode)는 effect 를 한 번 걷었다 다시 붙여서, 되돌리지 않으면
  // 첫 저장부터 «닫힘» 으로 보고 busy 를 영영 안 푼다.
  useEffect(() => {
    closed.current = false;
    return () => {
      closed.current = true;
      if (savedTimer.current) clearTimeout(savedTimer.current);
    };
  }, []);

  // 설정이 늦게 로드되면 동기화. rpcCustom 은 마운트 시 한 번만 초기화되므로(useState),
  // current 가 null 로 시작해 늦게 로드되는 경우 여기서 RPC 모드도 함께 재계산해야
  // 커스텀 RPC 가 "직접 입력"으로 안 뜨는 문제를 막는다.
  // 저장 안 한 변경이 있는 동안엔 다른 창의 언어 변경이 이 창을 다시 읽지 않게.
  useEffect(() => (dirty ? holdLangReload() : undefined), [dirty]);
  useEffect(() => {
    onGuard?.({ busy, dirty });
  }, [onGuard, busy, dirty]);
  useEffect(() => () => onGuard?.({ busy: false, dirty: false }), [onGuard]);

  // 저장 직후 아직 옛 current 가 내려와 있는 동안은 갈아 끼우지 않는다 — 저장한 값이 잠깐 옛 값으로 돌아가 보이고,
  // 그 사이 고치면 옛 체인을 기준으로 보내 «다른 창에서 네트워크가 바뀌었어요» 로 거절됐다.
  const staleCurrent = useRef<Settings | null>(null);
  // 다른 창이 저장해 current 가 바뀌었고 이 폼은 손대지 않았다면 새 값으로 갈아 끼운다.
  useEffect(() => {
    if (current && current === staleCurrent.current) return;
    staleCurrent.current = null;
    if (current && s && !dirty && !busy && current !== base.current) {
      base.current = current;
      setS(current);
      const c = chainFromId(current.chain_id);
      setRpcCustom(!rpcPresets(c).some((p) => p.url === presetUrl(current.rpc_url, c)));
    }
  }, [current, s, dirty, busy]);

  useEffect(() => {
    if (current && !s) {
      base.current = current;
      setS(current);
      const c = chainFromId(current.chain_id);
      setRpcCustom(!rpcPresets(c).some((p) => p.url === presetUrl(current.rpc_url, c)));
    }
  }, [current, s]);

  // 화면 안에서 쓰는 활성 체인 = 편집 중인 s 기준(토글하면 즉시 프리셋·경고가 따라온다).
  const chain = chainFromId(s?.chain_id);
  const presets = rpcPresets(chain);

  function field(key: keyof Settings, value: string) {
    setS((prev) => (prev ? { ...prev, [key]: value } : prev));
    setSaved(false);
    setDirty(true);
  }

  // 지금 고른 네트워크의 한도 — 없으면(옛 백엔드) 평평한 칸.
  const lim: NetLimits | null = s
    ? (s.limits?.[String(s.chain_id)] ?? { single_usdc: s.single_usdc, daily_usdc: s.daily_usdc, auto_approve_usdc: s.auto_approve_usdc })
    : null;
  const autopayOff = !lim || !(Number(lim.auto_approve_usdc) > 0);
  function limitField(key: LimitKey, value: string) {
    setS((prev) => {
      if (!prev) return prev;
      const id = String(prev.chain_id);
      const cur = prev.limits?.[id] ?? { single_usdc: prev.single_usdc, daily_usdc: prev.daily_usdc, auto_approve_usdc: prev.auto_approve_usdc };
      return { ...prev, limits: { ...prev.limits, [id]: { ...cur, [key]: value } } };
    });
    setSaved(false);
    setDirty(true);
  }

  function toggle(key: BoolSettingKey) {
    setS((prev) => {
      if (!prev) return prev;
      const cur = key === "notify_approval" || key === "notify_limit" ? (prev[key] ?? true) : Boolean(prev[key]);
      return { ...prev, [key]: !cur };
    });
    setSaved(false);
    setDirty(true);
  }

  function toggleMutedAccount(index: number) {
    setS((prev) => {
      if (!prev) return prev;
      const list = prev.notify_muted_accounts ?? [];
      const next = list.includes(index) ? list.filter((x) => x !== index) : [...list, index];
      return { ...prev, notify_muted_accounts: next };
    });
    setSaved(false);
    setDirty(true);
  }

  function toggleMutedAgent(id: string) {
    setS((prev) => {
      if (!prev) return prev;
      const list = prev.notify_muted_agents ?? [];
      const next = list.includes(id) ? list.filter((x) => x !== id) : [...list, id];
      return { ...prev, notify_muted_agents: next };
    });
    setSaved(false);
    setDirty(true);
  }

  // 체인 전환 — RPC "선택 종류"는 유지한다. 공식/PublicNode 는 체인별로 정의돼 있으니 새 체인 값으로
  // 매핑하고, 직접 입력한 커스텀 URL 만 새 체인 공식으로 되돌린다(커스텀은 보통 체인 전용 — 예: Alchemy
  // 키에 클러스터가 박힘) — 옛 체인 전용 RPC 가 새 체인에 남지 않게. 저장해야 적용.
  function selectChain(id: number) {
    if (s && s.chain_id === id) return;
    const next = chainFromId(id);
    setS((prev) => {
      if (!prev) return prev;
      const rpc_url = rpcCustom
        ? "" // 커스텀 → 새 체인 공식 (옛 체인 전용 URL 은 못 옮긴다)
        : chain.publicNode && presetUrl(prev.rpc_url, chain) === chain.publicNode
          ? (next.publicNode ?? "") // PublicNode 선택 유지 (없는 체인이면 그 체인 공식으로)
          : ""; // 공식 유지
      return { ...prev, chain_id: id, rpc_url };
    });
    setRpcCustom(false);
    setSaved(false);
    setDirty(true);
  }

  async function save() {
    if (!s) return;
    setBusy(true);
    setError(null);
    try {
      // 바꾼 칸만 보낸다 — 합치기는 백엔드가 한 줄로 서서 한다(settings.rs `save_settings_edit`).
      // 폼을 채운 원본이 없으면(있을 수 없지만) 전부 바꾼 것으로 — 예전 동작.
      const from = base.current;
      const changed: string[] = (Object.keys(s) as (keyof Settings)[]).filter(
        (k) =>
          k !== "limits" &&
          k !== "hide_balances" &&
          !(LIMIT_KEYS as readonly string[]).includes(k) &&
          (!from || JSON.stringify(s[k]) !== JSON.stringify(from[k])),
      );
      // 네트워크를 바꾼 저장이면 RPC 는 늘 보낸다 — 옛 체인용 커스텀 RPC(다른 창이 넣었을 수도)가 새 체인에 남지 않게.
      if (from && s.chain_id !== from.chain_id && !changed.includes("rpc_url")) changed.push("rpc_url");
      // 체인별 한도는 칸 하나씩 — 다른 창이 고친 다른 네트워크 한도를 되돌리지 않게.
      for (const [id, l] of Object.entries(s.limits ?? {})) {
        for (const k of LIMIT_KEYS) {
          if (!from || from.limits?.[id]?.[k] !== l[k]) changed.push(`limits.${id}.${k}`);
        }
      }
      // 잠긴 채 보호 대상 칸(한도·자율 결제)을 바꾸는 저장이면 비밀번호로 잠금을 풀고 다시(설정 보호 — `lib/sealUnlock`).
      await withUnlock(() =>
        invoke("save_settings_edit", {
          form: s,
          changed,
          baseChainId: from?.chain_id ?? s.chain_id,
        }),
      );
      if (closed.current) return; // 저장 도중 닫혔으면 늦은 setState 를 막는다
      // 설정에 머문다. 폼 기준을 지금 값으로 — 부모가 다시 읽어 온 값(백엔드가 정규화한 것)이 오면 위 effect 가 갈아 끼운다.
      base.current = s;
      staleCurrent.current = current;
      setSaved(true);
      setDirty(false);
      setBusy(false);
      onSaved();
      if (savedTimer.current) clearTimeout(savedTimer.current);
      savedTimer.current = setTimeout(() => setSaved(false), 1600);
    } catch (e) {
      if (closed.current) return;
      const msg = String(e);
      setError(msg);
      // 큰 창은 한 묶음만 보인다 — 오류가 가리키는 칸이 숨은 묶음에 있으면 그 묶음으로 옮긴다.
      if (isWindow) {
        const g: GroupId | null = /RPC|자동 잠금|auto-lock/i.test(msg)
          ? "security"
          : /자율 결제|autopay|한도|limit/i.test(msg)
            ? "pay"
            : /네트워크|network|체인|chain/i.test(msg)
              ? "network"
              : null;
        if (g) setNavId(g);
      }
      setBusy(false);
    }
  }

  // 수동 닫기 — 닫힘 표시 후 닫는다(늦은 setState 방지).
  function close() {
    closed.current = true;
    onClose();
  }

  // 큰 창 — 왼쪽 묶음 목록에서 고른 묶음 하나만 오른쪽에. 값은 폼 하나라 묶음을 옮겨도 그대로다.
  // 비즈니스 모드가 이미 활성화돼 있으면 전환 메뉴를 숨기고 왼쪽 레일 «비즈니스» 화면으로 일원화한다.
  const groups: { id: GroupId; label: string }[] = [
    { id: "app", label: t("앱", "App") },
    { id: "network", label: t("네트워크", "Network") },
    { id: "pay", label: t("결제", "Payments") },
    { id: "notify", label: t("알림", "Notifications") },
    { id: "security", label: t("보안", "Security") },
    ...(!businessOn ? [{ id: "business" as const, label: t("비즈니스 모드", "Business mode") }] : []),
    { id: "about", label: t("정보", "About") },
  ];
  const [navId, setNavId] = useState<GroupId>(() =>
    initialGroup === "network" ? "network" : initialGroup === "business" && !businessOn ? "business" : "app",
  );
  const activeId: GroupId = businessOn && navId === "business" ? "app" : navId;
  const activeGroup = groups.find((g) => g.id === activeId) ?? groups[0];
  const body = (
    <>
      {!s ? (
        <motion.section {...enter} className={cn(cardBase, "px-6 py-10")}>
          <div className="flex flex-col items-center">
            <Loader2 size={24} className="animate-spin text-[var(--color-ok)]" />
            <p className="mt-3 text-md text-[var(--color-ink-500)]">
              {t("설정 불러오는 중…", "Loading settings…")}
            </p>
          </div>
        </motion.section>
      ) : (
        // 저장 중(busy)엔 폼 전체를 잠가, 그 사이 입력이 조용히 버려지지 않게 한다.
        <fieldset disabled={busy} className="flex flex-col gap-3 win:gap-0 border-0 p-0 m-0 min-w-0">
          <SettingsFormSections
            s={s}
            accounts={accounts}
            lim={lim!}
            chain={chain}
            presets={presets}
            autopayOff={autopayOff}
            rpcCustom={rpcCustom}
            setRpcCustom={setRpcCustom}
            dirty={dirty}
            savedChain={savedChain}
            trusted={trusted}
            trustedError={trustedError}
            reloadTrusted={reloadTrusted}
            addTrusted={addTrusted}
            revokeTrusted={revokeTrusted}
            autostart={autostart}
            autostartError={autostartError}
            toggleAutostart={toggleAutostart}
            menubar={menubar}
            menubarError={menubarError}
            toggleMenubar={toggleMenubar}
            field={field}
            limitField={limitField}
            toggle={toggle}
            toggleMutedAccount={toggleMutedAccount}
            toggleMutedAgent={toggleMutedAgent}
            selectChain={selectChain}
          />

          {error && <p className="text-sm text-[var(--color-danger)] break-all win:mb-3">{error}</p>}

          <div className={cn("mt-2 flex items-center gap-3", isWindow && (activeId === "business" || activeId === "about") && "hidden")}>
            <button type="button" onClick={save} disabled={busy || !dirty} className={cn(primaryBtn, "h-9 px-5 rounded-xl font-semibold win:w-auto")}>
              {busy && <Loader2 size={15} className="animate-spin" />}
              {t("저장하기", "Save")}
            </button>
            <AnimatePresence>
              {saved && (
                <motion.span
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.18 }}
                  className="shrink-0 inline-flex items-center gap-1 text-sm text-[var(--color-ink-500)]"
                >
                  <Check size={13} />
                  {t("저장됨", "Saved")}
                </motion.span>
              )}
            </AnimatePresence>
          </div>
        </fieldset>
      )}

      {/* 비즈니스 모드(미활성 시)·정보 — 폼 밖이라 fieldset 바깥에 둔다. */}
      {!businessOn && <BusinessSection onOpenBusiness={onOpenBusiness} />}
      <AboutSection />
    </>
  );
  // 큰 창 — 도움말과 같은 틀: 왼쪽 끝까지 깔린 회색 단(묶음 목록, 늘 열림) / 오른쪽 고른 묶음 하나.
  if (isWindow) {
    return (
      <NavCtx.Provider value={activeGroup.label}>
        <RailPage
          title={t("설정", "Settings")}
          nav={
            <ul className="flex flex-col gap-0.5" aria-label={t("설정 묶음", "Settings groups")}>
              {groups.map((g) => (
                <li key={g.id}>
                  <Selectable on={activeId === g.id} onClick={() => setNavId(g.id)} className="px-3 py-2">
                    <span className={cn("text-md", activeId === g.id ? cn(ink, "font-semibold") : inkSoft)}>{g.label}</span>
                  </Selectable>
                </li>
              ))}
            </ul>
          }
        >
          <div className="flex flex-col max-w-[680px]">{body}</div>
        </RailPage>
      </NavCtx.Provider>
    );
  }
  return (
    <NavCtx.Provider value={null}>
      <main className={pageShell}>
        <div className={cn(pageColumn, "flex flex-col gap-3")}>
          <ScreenHeader icon={<SettingsIcon size={12} />} title={t("설정", "Settings")} onClose={close} closeDisabled={busy} />
          <div className="flex flex-col gap-3">{body}</div>
        </div>
      </main>
    </NavCtx.Provider>
  );
}
