// 실행 중인 데스크톱 OS 판별 — 제목 표시줄·단축키·시스템 트레이 문구 분기용.

export type DesktopPlatform = "macos" | "windows" | "other";

type NavigatorWithUAData = Navigator & {
  userAgentData?: { platform?: string };
};

export function detectPlatform(
  uaPlatform: string,
  navPlatform: string,
  userAgent: string,
): DesktopPlatform {
  const raw = `${uaPlatform} ${navPlatform} ${userAgent}`.toLowerCase();
  if (raw.includes("win")) return "windows";
  if (raw.includes("mac")) return "macos";
  return "other";
}

function currentPlatform(): DesktopPlatform {
  if (typeof navigator === "undefined") return "macos";
  const uaPlatform = (navigator as NavigatorWithUAData).userAgentData?.platform ?? "";
  return detectPlatform(uaPlatform, navigator.platform ?? "", navigator.userAgent ?? "");
}

export const platform: DesktopPlatform = currentPlatform();
export const isMac = platform === "macos";
export const isWindows = platform === "windows";
/** macOS 큰 창은 신호등만 남긴 오버레이 제목 표시줄이라 상단 끌기 띠·신호등 여백이 필요하다. */
export const hasOverlayTitlebar = isMac;

/** 첫 프레임 전에 `<html>` 에 OS·제목 표시줄 표식을 단다(App.css `win-native:` 변형 기준). */
export function markPlatform(): void {
  if (typeof document === "undefined") return;
  document.documentElement.dataset.os = platform;
  if (hasOverlayTitlebar) {
    document.documentElement.dataset.overlayTitlebar = "true";
  } else {
    delete document.documentElement.dataset.overlayTitlebar;
  }
}
