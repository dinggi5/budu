// 앱 루트 — 지갑 상태(없음/정상)에 따라 첫 화면을 고른다.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { WalletStatus } from "@/lib/types";
import { initLang, t } from "@/lib/i18n";
import { secondaryBtn, shell } from "@/components/ui";
import { SetupScreen } from "@/screens/SetupScreen";
import { WalletScreen } from "@/screens/WalletScreen";
import { isWindow, markWindowKind } from "@/lib/win";
import { hasOverlayTitlebar, isMac, markPlatform } from "@/lib/platform";
import { notifySync, useSync } from "@/lib/sync";
import "./App.css";

// 첫 프레임 전에 — 팝오버/큰 창과 OS 제목 표시줄 형태를 표시한다.
markWindowKind();
markPlatform();

/** 큰 창의 맨 위 띠(macOS 오버레이 제목 표시줄 전용) — 제목 막대를 숨겼으니 여기를 잡고 창을 옮긴다. 두 번 누르면 확대.
 *  내용보다 위에 있지만 셸의 윗여백(win:pt) 안에만 걸쳐 버튼을 가리지 않는다. */
function DragStrip() {
  return <div data-tauri-drag-region className="fixed inset-x-0 top-0 h-8 z-30" aria-hidden />;
}

function App() {
  const view = <AppView />;
  return isWindow && hasOverlayTitlebar ? (
    <>
      <DragStrip />
      {view}
    </>
  ) : (
    view
  );
}

function AppView() {
  const [status, setStatus] = useState<WalletStatus | null>(null);
  const [statusError, setStatusError] = useState<string | null>(null);
  // 지갑 생성 직후 시드 백업 퀴즈 진행 중 — 포커스 복귀 동기화가 SetupScreen 을 홈으로 갈아치우지 않게 고정한다.
  const [onboarding, setOnboarding] = useState(false);
  const onboardingRef = useRef(false);
  onboardingRef.current = onboarding;

  const loadStatus = useCallback((silent = false) => {
    invoke<WalletStatus>("get_wallet_status")
      .then((next) => {
        // 지갑 생성 직후 백업 절차 중에는 포커스 복귀 동기화로 SetupScreen 을 강제 종료하지 않는다.
        if (onboardingRef.current && next.state === "encrypted") return;
        setStatus(next);
        setStatusError(null);
      })
      .catch((e) => {
        if (!silent) setStatusError(String(e));
      });
  }, []);

  useEffect(() => {
    void initLang();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      if (!mod || e.altKey || e.shiftKey) return;
      if (e.key.toLowerCase() !== "w") return;
      e.preventDefault();
      void invoke("hide_main_window");
    };
    // WKWebView 기본 우클릭 메뉴(Reload 등) 차단 — 텍스트 입력칸·실제 선택 영역 위 우클릭만 기본 편집 메뉴 유지.
    const onContextMenu = (e: MouseEvent) => {
      const el =
        e.target instanceof Element
          ? e.target
          : (e.target as Node | null)?.parentElement ?? null;
      const editable = el?.closest(
        'textarea, [contenteditable]:not([contenteditable="false"]), input:not([type="checkbox"]):not([type="radio"]):not([type="button"]):not([type="submit"]):not([type="reset"]):not([type="range"]):not([type="color"]):not([type="file"])',
      );
      if (editable) return;
      const sel = window.getSelection();
      if (sel && sel.rangeCount > 0 && sel.toString().trim().length > 0) {
        const rectHit = Array.from(sel.getRangeAt(0).getClientRects()).some(
          (r) => e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom,
        );
        if (rectHit) return;
      }
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("contextmenu", onContextMenu);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("contextmenu", onContextMenu);
    };
  }, []);

  useEffect(() => {
    loadStatus(false);
  }, [loadStatus]);

  useSync(() => {
    void initLang();
    loadStatus(true);
  });

  if (!status && !statusError) {
    return (
      <main className={shell}>
        <div />
        <span className="text-md text-[var(--color-ink-300)]">
          {t("지갑 여는 중…", "Opening your wallet…")}
        </span>
        <div />
      </main>
    );
  }

  if (statusError && !status) {
    return (
      <main className={shell}>
        <div />
        <div className="flex flex-col items-center gap-3 max-w-md text-center">
          <p className="text-sm text-[var(--color-danger)]">
            {t("지갑 상태 확인 실패: ", "Couldn't read wallet status: ")}
            {statusError}
          </p>
          <button type="button" onClick={() => loadStatus(false)} className={secondaryBtn}>
            {t("다시 시도", "Try again")}
          </button>
        </div>
        <div />
      </main>
    );
  }

  if (onboarding || status!.state !== "encrypted") {
    return (
      <SetupScreen
        onCreated={() => setOnboarding(true)}
        onDone={(address, backedUp) => {
          setOnboarding(false);
          setStatusError(null);
          setStatus({
            state: "encrypted",
            address,
            backed_up: backedUp,
            accounts: [{ index: 0, address, label: "" }],
            active: 0,
          });
          notifySync();
        }}
      />
    );
  }

  return (
    <WalletScreen
      address={status!.address!}
      initialBackedUp={status!.backed_up}
      accounts={status!.accounts}
      active={status!.active}
      onWalletChange={(next) => {
        setStatus(next);
        setStatusError(null);
        notifySync();
      }}
    />
  );
}

export default App;
