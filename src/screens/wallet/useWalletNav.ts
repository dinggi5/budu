import { useCallback, useEffect, useRef, useState } from "react";
import type { RailPage } from "@/screens/WindowHome";
import type { Scope } from "@/screens/ledger/parts";
import { takeReturnPage } from "@/lib/i18n";
import { isWindow } from "@/lib/win";
import { notifySync } from "@/lib/sync";
import { HISTORY_PAGE } from "@/lib/useHistory";

/** 언어를 바꿔 다시 읽은 큰 창이면 설정으로 돌아간다 — 모듈이 읽힐 때 한 번 꺼내 두고, 첫 마운트가 한 번만 쓴다
 *  (StrictMode 의 두 번 부르기·나중 재마운트에 다시 설정이 열리지 않게). */
let pendingReturn: string | null = isWindow ? takeReturnPage() : null;
function returnToSettings(): boolean {
  return pendingReturn?.startsWith("settings") ?? false;
}

export function useWalletNav({
  loadLimits,
  setHistoryPage,
}: {
  loadLimits: () => void;
  setHistoryPage: (n: number) => void;
}) {
  const [showBackup, setShowBackup] = useState(false);
  // 설정에서 언어를 바꿔 창을 다시 읽었으면 설정으로 돌아온다(큰 창에서만 — 팝오버엔 설정이 없다).
  const [showSettings, setShowSettings] = useState(() => returnToSettings());
  // 언어를 «앱» 묶음에서 바꿨으면 그 묶음으로 돌아간다.
  const [settingsGroup, setSettingsGroup] = useState<"app" | "network" | undefined>(() =>
    pendingReturn === "settings:app" ? "app" : undefined,
  );
  useEffect(() => {
    pendingReturn = null;
  }, []);
  const [showVault, setShowVault] = useState(false);
  const [showHistory, setShowHistory] = useState(false);
  const [showHelp, setShowHelp] = useState(false);
  const [helpTopic, setHelpTopic] = useState<string | undefined>(undefined);
  const [showConnect, setShowConnect] = useState(false);
  // 큰 창의 판매자 페이지. 작업은 내역(장부)의 왼쪽 단에서 고른다.
  const [ledgerScope, setLedgerScope] = useState<Scope>("all");
  const [showSellers, setShowSellers] = useState(false);

  // 큰 창(시안 B «장부»): 왼쪽 레일이 늘 있고, 하위 화면은 레일 오른쪽에 뜬다. 팝오버는 레일 없이 미니.
  const railPage: RailPage = showBackup
    ? "backup"
    : showSettings
      ? "settings"
      : showVault
        ? "vault"
        : showHistory
          ? "history"
          : showHelp
            ? "help"
            : showConnect
              ? "connect"
              : showSellers
                ? "sellers"
                : "home";

  // 설정 화면이 저장 중이거나 저장 안 한 변경이 있으면 레일로 그냥 떠나지 않는다 —
  // 저장 중에 떠나면 SettingsScreen 이 언마운트돼 저장 뒤의 다시 읽기(onClose)가 안 불리고, 변경은 말없이 버려진다.
  // `since` = busy 가 켜진 시각. 저장이 응답하지 않으면(닫기도 busy 로 잠긴다) 레일까지 영영 막히지 않게 10초 뒤엔 놓아준다.
  const settingsGuard = useRef({ busy: false, dirty: false, since: 0 });
  const onSettingsGuard = useCallback((g: { busy: boolean; dirty: boolean }) => {
    const prev = settingsGuard.current;
    settingsGuard.current = { ...g, since: g.busy ? (prev.busy ? prev.since : Date.now()) : 0 };
  }, []);
  const [leaveTo, setLeaveTo] = useState<RailPage | null>(null);
  // 설정이 스스로 닫혔으면(예: 뒤에서 저장이 끝남) 묻던 것도 거둔다 — 남아 있으면 «버리고 이동» 이 거짓말이 된다.
  useEffect(() => {
    if (!showSettings) setLeaveTo(null);
  }, [showSettings]);
  useEffect(() => {
    if (!leaveTo) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setLeaveTo(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [leaveTo]);

  const leavePage = (p: RailPage) => {
    if (showSettings && p !== "settings") {
      setSettingsGroup(undefined); // 레일로 떠나도 다음엔 첫 묶음부터
      // 「닫기」 와 같은 뒷일 — 한도 다시 읽기·다른 창 알림.
      loadLimits();
      notifySync();
    }
    if (p !== "help") setHelpTopic(undefined);
    setShowBackup(p === "backup");
    setShowSettings(p === "settings");
    setShowVault(p === "vault");
    setShowHelp(p === "help");
    setShowConnect(p === "connect");
    setShowSellers(p === "sellers");
    // 작업·판매자도 내역을 읽어 묶는다 — 「더 보기」 로 늘린 줄 수는 내역에서만 의미가 있다.
    // 이미 내역이면 「더 보기」로 늘린 줄 수를 되돌리지 않는다.
    if (p === "history" && !showHistory) setHistoryPage(HISTORY_PAGE);
    setShowHistory(p === "history");
  };

  const navigate = (p: RailPage, nextHelpTopic?: string) => {
    if (p === railPage && (p !== "help" || !nextHelpTopic || nextHelpTopic === helpTopic)) return;
    if (showSettings) {
      const g = settingsGuard.current;
      if (g.busy && Date.now() - g.since < 10_000) return; // 저장이 끝나면 화면이 스스로 닫힌다
      if (settingsGuard.current.dirty) {
        setHelpTopic(p === "help" ? nextHelpTopic : undefined);
        setLeaveTo(p);
        return;
      }
    }
    setHelpTopic(p === "help" ? nextHelpTopic : undefined);
    leavePage(p);
  };

  const goPage = (p: RailPage) => navigate(p);

  const openJob = (label: string) => {
    setLedgerScope(`job:${label}`);
    navigate("history");
  };

  const openHelp = (topic?: string) => {
    navigate("help", topic);
  };

  return {
    showBackup,
    setShowBackup,
    showSettings,
    setShowSettings,
    settingsGroup,
    setSettingsGroup,
    showVault,
    showHistory,
    showHelp,
    helpTopic,
    openHelp,
    showConnect,
    showSellers,
    ledgerScope,
    setLedgerScope,
    railPage,
    onSettingsGuard,
    leaveTo,
    setLeaveTo,
    leavePage,
    goPage,
    openJob,
  };
}
