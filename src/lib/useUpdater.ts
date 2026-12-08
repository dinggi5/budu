// 앱 내 자동 업데이트 상태 스토어 — 창 열기 자동 확인(기본 켜짐)과 설정 «정보» 탭 UI가 같은 상태를 공유한다.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { version as APP_VERSION } from "../../package.json";

export type UpdateInfo = {
  available: boolean;
  current_version: string;
  version: string | null;
  notes: string | null;
  date: string | null;
};

export type UpdaterStatus = "idle" | "checking" | "up-to-date" | "available" | "installing" | "error";

export type UpdateProgress = { downloaded: number; total: number | null };

type Snapshot = {
  autoCheck: boolean | null;
  autoCheckError: boolean;
  status: UpdaterStatus;
  info: UpdateInfo | null;
  progress: UpdateProgress | null;
  error: string | null;
};

let snap: Snapshot = {
  autoCheck: null,
  autoCheckError: false,
  status: "idle",
  info: null,
  progress: null,
  error: null,
};

let bootStarted = false;
let busyCheck = false;
let busyInstall = false;
const listeners = new Set<() => void>();

function emit(patch: Partial<Snapshot>) {
  snap = { ...snap, ...patch };
  for (const fn of listeners) fn();
}

export const currentAppVersion = APP_VERSION;

export async function loadAutoCheckPref() {
  try {
    const v = await invoke<boolean>("get_auto_check_update");
    emit({ autoCheck: v, autoCheckError: false });
    return v;
  } catch {
    emit({ autoCheckError: true });
    return false;
  }
}

export async function toggleAutoCheckPref() {
  const next = !(snap.autoCheck ?? true);
  try {
    await invoke("set_auto_check_update", { on: next });
    emit({ autoCheck: next, autoCheckError: false });
  } catch {
    emit({ autoCheckError: true });
  }
}

export async function checkForUpdateNow(silent = false) {
  if (busyCheck || busyInstall) return;
  busyCheck = true;
  if (!silent) emit({ status: "checking", error: null });
  try {
    const info = await invoke<UpdateInfo>("check_for_update");
    emit({
      status: info.available ? "available" : "up-to-date",
      info,
      error: null,
    });
  } catch (e) {
    if (!silent) {
      emit({ status: "error", error: String(e) });
    }
  } finally {
    busyCheck = false;
  }
}

export async function installUpdateNow() {
  if (busyInstall || busyCheck) return;
  busyInstall = true;
  emit({ status: "installing", progress: { downloaded: 0, total: null }, error: null });
  let unlisten: (() => void) | undefined;
  try {
    if (!import.meta.env.BUDU_BROWSER_DEMO) {
      unlisten = await listen<UpdateProgress>("updater-progress", (ev) => {
        emit({ progress: ev.payload });
      });
    }
    await invoke("install_update", { expectedVersion: snap.info?.version ?? null });
  } catch (e) {
    emit({
      status: snap.info?.available ? "available" : "error",
      progress: null,
      error: String(e),
    });
  } finally {
    unlisten?.();
    busyInstall = false;
  }
}

/** 큰 창 시작 시 1회 — 자동 확인 설정이 켜져 있으면 3초 뒤 조용히 최신 버전만 확인한다(강제 재시작 없음). */
export function useBootUpdateCheck(enabled: boolean) {
  useEffect(() => {
    if (!enabled || bootStarted || import.meta.env.BUDU_BROWSER_DEMO) return;
    const timer = window.setTimeout(() => {
      if (bootStarted) return;
      bootStarted = true;
      void loadAutoCheckPref().then((on) => {
        if (on) void checkForUpdateNow(true);
      });
    }, 3000);
    return () => window.clearTimeout(timer);
  }, [enabled]);
}

export function useUpdater() {
  const [state, setState] = useState<Snapshot>(snap);

  useEffect(() => {
    const sync = () => setState(snap);
    listeners.add(sync);
    if (snap.autoCheck === null) {
      void loadAutoCheckPref();
    }
    return () => {
      listeners.delete(sync);
    };
  }, []);

  return {
    ...state,
    currentVersion: snap.info?.current_version ?? APP_VERSION,
    toggleAutoCheck: toggleAutoCheckPref,
    checkNow: () => void checkForUpdateNow(false),
    installNow: () => void installUpdateNow(),
  };
}
