// 설정 «정보» 탭의 자동 업데이트 영역 — 자동 확인 토글 · 수동 업데이트 확인 · 원클릭 설치(진행률).

import { Download, Loader2, RefreshCw } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { useUpdater } from "@/lib/useUpdater";
import { ToggleRow } from "./Section";

function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(1)} MB`;
}

export function UpdateSection({ dirty }: { dirty: boolean }) {
  const u = useUpdater();
  const busy = u.status === "checking" || u.status === "installing";
  const pct =
    u.progress && u.progress.total && u.progress.total > 0
      ? Math.min(100, Math.round((u.progress.downloaded / u.progress.total) * 100))
      : null;

  return (
    <>
      <ToggleRow
        title={t("앱 실행 시 자동으로 업데이트 확인", "Check for updates at startup")}
        desc={
          u.autoCheckError
            ? t("현재 상태를 확인하거나 저장하지 못했습니다.", "Couldn't read or save this setting.")
            : t(
                "오프라인이나 폐쇄망 환경에서는 꺼 둘 수 있습니다.",
                "Turn off in offline or restricted networks.",
              )
        }
        checked={u.autoCheck ?? true}
        onToggle={() => void u.toggleAutoCheck()}
      />

      <div className="px-4 py-3.5 space-y-3">
        <div className="flex items-center justify-between gap-3">
          <div className="min-w-0 pr-2">
            <p className="text-md">
              {t("앱 업데이트", "App updates")}{" "}
              <span className="num text-sm text-[var(--color-ink-500)]">v{u.currentVersion}</span>
            </p>
            <p className="mt-0.5 text-sm leading-snug text-[var(--color-ink-500)]">
              {u.status === "checking"
                ? t("새 버전을 확인하는 중입니다…", "Checking for updates…")
                : u.status === "up-to-date"
                  ? t("최신 버전을 사용 중입니다.", "You are on the latest version.")
                  : u.status === "available" && u.info?.version
                    ? t(`새 버전 v${u.info.version} 을 설치할 수 있습니다.`, `Version v${u.info.version} is ready to install.`)
                    : u.status === "installing"
                      ? t("업데이트를 내려받아 검증하는 중입니다…", "Downloading and verifying the update…")
                      : t("서명된 공식 릴리스만 확인해 설치합니다.", "Only signed official releases are installed.")}
            </p>
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={u.checkNow}
            className={cn(
              "shrink-0 h-8 px-3.5 rounded-[var(--radius-pill)] text-sm font-medium inline-flex items-center gap-1.5 transition-colors disabled:opacity-50",
              "bg-[var(--color-ivory-200)] text-[var(--color-ink-700)] hover:text-[var(--color-ink-900)]",
              "dark:bg-[var(--color-night-700)] dark:text-[var(--color-night-ink-soft)] dark:hover:text-[var(--color-night-ink)]",
            )}
          >
            {u.status === "checking" ? <Loader2 size={13} className="animate-spin" /> : <RefreshCw size={13} />}
            {t("업데이트 확인", "Check now")}
          </button>
        </div>

        {(u.status === "available" || u.status === "installing") && u.info?.version && (
          <div className="rounded-[var(--radius-card)] bg-[var(--color-ivory-200)]/80 dark:bg-[var(--color-night-800)] px-3.5 py-3 space-y-2.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-sm font-semibold text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
                Budu v{u.info.version}
              </span>
              {u.info.date && <span className="num text-sm text-[var(--color-ink-500)]">{u.info.date.slice(0, 10)}</span>}
            </div>
            {u.info.notes && (
              <p className="text-sm leading-relaxed text-[var(--color-ink-500)] whitespace-pre-line line-clamp-4">
                {u.info.notes}
              </p>
            )}
            {u.status === "installing" && (
              <div className="space-y-1">
                <div className="h-1.5 rounded-full overflow-hidden bg-[var(--color-ivory-300)] dark:bg-[var(--color-night-700)]">
                  <div
                    className="h-full rounded-full bg-[var(--color-ok)] transition-[width] duration-[var(--duration-fast)]"
                    style={{ width: `${pct ?? 35}%` }}
                  />
                </div>
                <p className="num text-sm text-[var(--color-ink-500)]">
                  {u.progress
                    ? u.progress.total
                      ? `${formatBytes(u.progress.downloaded)} / ${formatBytes(u.progress.total)} (${pct ?? 0}%)`
                      : formatBytes(u.progress.downloaded)
                    : t("준비 중…", "Preparing…")}
                </p>
              </div>
            )}
            {dirty && (
              <p className="text-sm text-[var(--color-danger)]">
                {t(
                  "저장하지 않은 설정 변경이 있습니다. 먼저 저장한 뒤 업데이트해 주십시오.",
                  "Save your settings changes before installing the update.",
                )}
              </p>
            )}
            <button
              type="button"
              disabled={busy || dirty}
              onClick={u.installNow}
              className="h-8 px-4 rounded-[var(--radius-pill)] text-sm font-semibold inline-flex items-center gap-1.5 bg-[var(--color-ok)] text-[var(--color-ok-fg)] hover:bg-[var(--color-ok-hover)] disabled:opacity-50 transition-colors"
            >
              {u.status === "installing" ? <Loader2 size={13} className="animate-spin" /> : <Download size={13} />}
              {u.status === "installing" ? t("설치 중…", "Installing…") : t("지금 업데이트", "Update now")}
            </button>
          </div>
        )}

        {u.error && <p className="text-sm text-[var(--color-danger)] break-words">{u.error}</p>}
      </div>
    </>
  );
}
