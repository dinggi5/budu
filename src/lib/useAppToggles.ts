// 앱이 관리하는 즉시 적용 토글 — 로그인 시 자동 시작·메뉴바 아이콘(설정 «저장하기» 와 무관).
// 읽기 실패를 임의 기본값으로 감추지 않고, 연속 토글 경합을 직렬화한다.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export function useAppToggles() {
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [menubar, setMenubar] = useState<boolean | null>(null);
  const [autostartError, setAutostartError] = useState<boolean>(false);
  const [menubarError, setMenubarError] = useState<boolean>(false);
  const autostartBusy = useRef(false);
  const menubarBusy = useRef(false);

  useEffect(() => {
    let live = true;
    invoke<boolean>("get_autostart")
      .then((v) => {
        if (live) {
          setAutostart(v);
          setAutostartError(false);
        }
      })
      .catch(() => {
        if (live) setAutostartError(true);
      });
    invoke<boolean>("get_menubar")
      .then((v) => {
        if (live) {
          setMenubar(v);
          setMenubarError(false);
        }
      })
      .catch(() => {
        if (live) setMenubarError(true);
      });
    return () => {
      live = false;
    };
  }, []);

  async function toggleAutostart() {
    if (autostart === null || autostartBusy.current) return;
    autostartBusy.current = true;
    const next = !autostart;
    setAutostart(next);
    setAutostartError(false);
    try {
      await invoke("set_autostart", { enabled: next });
    } catch {
      setAutostartError(true);
      await invoke<boolean>("get_autostart")
        .then(setAutostart)
        .catch(() => setAutostart(!next));
    } finally {
      autostartBusy.current = false;
    }
  }

  async function toggleMenubar() {
    if (menubar === null || menubarBusy.current) return;
    menubarBusy.current = true;
    const next = !menubar;
    setMenubar(next);
    setMenubarError(false);
    try {
      await invoke("set_menubar", { on: next });
    } catch {
      setMenubarError(true);
      await invoke<boolean>("get_menubar")
        .then(setMenubar)
        .catch(() => setMenubar(!next));
    } finally {
      menubarBusy.current = false;
    }
  }

  return { autostart, autostartError, toggleAutostart, menubar, menubarError, toggleMenubar };
}
