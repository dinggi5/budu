// 앱이 관리하는 즉시 적용 토글 — 로그인 시 자동 시작·메뉴바 아이콘(설정 «저장하기» 와 무관).

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export function useAppToggles() {
  // 로그인 시 자동 시작 — OS 로그인 아이템 상태가 진실 원천이라 즉시 적용(저장 버튼과 무관).
  const [autostart, setAutostart] = useState<boolean | null>(null);
  // 메뉴바 아이콘 — 앱 관리 필드라 저장 버튼과 무관하게 즉시 적용.
  const [menubar, setMenubar] = useState<boolean | null>(null);

  useEffect(() => {
    invoke<boolean>("get_autostart")
      .then(setAutostart)
      .catch(() => setAutostart(false));
    invoke<boolean>("get_menubar")
      .then(setMenubar)
      .catch(() => setMenubar(true));
  }, []);

  async function toggleAutostart() {
    if (autostart === null) return;
    const next = !autostart;
    setAutostart(next); // 낙관적 반영, 실패하면 원복
    try {
      await invoke("set_autostart", { enabled: next });
    } catch {
      setAutostart(!next);
    }
  }

  async function toggleMenubar() {
    if (menubar === null) return;
    const next = !menubar;
    setMenubar(next); // 낙관적 반영, 실패하면 원복
    try {
      await invoke("set_menubar", { on: next });
    } catch {
      setMenubar(!next);
    }
  }

  return { autostart, toggleAutostart, menubar, toggleMenubar };
}
