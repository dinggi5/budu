// 설정 «알림» 묶음 — 종류별 OS 알림 토글(승인 요청 · 자동 결제 완료 · 한도·예산 경고 · 보안 경고) + 계정·AI별 필터.

import { useState } from "react";
import { Bell, ChevronDown, ChevronRight } from "lucide-react";
import { cn } from "@/lib/cn";
import { accountName } from "@/lib/format";
import { t } from "@/lib/i18n";
import type { Account, AgentId, Settings } from "@/lib/types";
import { RowGroup, Section, ToggleRow } from "./parts";

const AGENT_OPTIONS: { id: AgentId; label: string }[] = [
  { id: "claude-code", label: "Claude Code" },
  { id: "codex", label: "Codex" },
  { id: "antigravity", label: "Antigravity" },
];

export function NotifySection({
  s,
  accounts,
  onToggle,
  onToggleMutedAccount,
  onToggleMutedAgent,
}: {
  s: Settings;
  accounts: Account[];
  onToggle: (key: "notify_approval" | "notify_auto" | "notify_limit" | "notify_hide_amount") => void;
  onToggleMutedAccount: (index: number) => void;
  onToggleMutedAgent: (id: string) => void;
}) {
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const mutedAccounts = s.notify_muted_accounts ?? [];
  const mutedAgents = s.notify_muted_agents ?? [];
  const filterCount = mutedAccounts.length + mutedAgents.length;

  return (
    <Section icon={<Bell size={13} className="text-[var(--color-ok)]" />} title={t("알림", "Notifications")} delay={0.06}>
      <RowGroup first>
        <ToggleRow
          title={t("승인 요청", "Approval requests")}
          desc={t(
            "AI가 사람 승인이 필요한 결제를 요청하면 macOS 알림을 보냅니다.",
            "Sends a macOS notification when an AI asks for your approval.",
          )}
          checked={s.notify_approval ?? true}
          onToggle={() => onToggle("notify_approval")}
        />
        <ToggleRow
          title={t("자동 결제 완료", "Autopay completed")}
          desc={t(
            "자율 결제나 프로젝트 예산으로 자동 승인된 결제를 알립니다.",
            "Notifies you after an automatic payment completes.",
          )}
          checked={s.notify_auto}
          onToggle={() => onToggle("notify_auto")}
        />
        <ToggleRow
          title={t("한도 · 예산 경고", "Limit & budget warnings")}
          desc={t(
            "설정한 한도나 AI 예산 밖의 결제가 막혔을 때 알립니다.",
            "Notifies you when a payment is blocked by a limit or AI budget.",
          )}
          checked={s.notify_limit ?? true}
          onToggle={() => onToggle("notify_limit")}
        />
        <ToggleRow
          title={t("알림에 금액 숨기기", "Hide amounts in notifications")}
          desc={t("알림 제목과 본문에 금액이 보이지 않게 합니다.", "Hides amounts in macOS notifications.")}
          checked={s.notify_hide_amount}
          onToggle={() => onToggle("notify_hide_amount")}
        />
        {/* 보안 경고는 항상 켜짐 — 설정 변조·화면 응답 없음 등은 끌 수 없다. */}
        <div className="flex items-start justify-between gap-4 opacity-70">
          <div className="min-w-0">
            <p className="text-md text-[var(--color-ink-900)] dark:text-[var(--color-night-ink)]">
              {t("보안 경고", "Security alerts")}
            </p>
            <p className="mt-0.5 text-sm leading-relaxed text-[var(--color-ink-500)]">
              {t(
                "설정 변조 위험이나 화면 오류 경고는 항상 켜져 있습니다.",
                "Settings tampering and window error alerts stay always on.",
              )}
            </p>
          </div>
          <span className="shrink-0 text-sm font-semibold text-[var(--color-ok)] pt-0.5">
            {t("항상 켜짐", "Always on")}
          </span>
        </div>
      </RowGroup>

      {/* 고급 옵션: 계정별 / AI 에이전트별 알림 필터 */}
      <div className="mt-6 pt-4 border-t border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]">
        <button
          type="button"
          onClick={() => setAdvancedOpen((v) => !v)}
          aria-expanded={advancedOpen}
          className="inline-flex items-center gap-1.5 text-md text-[var(--color-ink-700)] dark:text-[var(--color-night-ink-soft)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)] transition-colors"
        >
          {advancedOpen ? <ChevronDown size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />}
          <span>{t("계정 · AI별 알림 필터", "Filter by account or AI")}</span>
          {filterCount > 0 && (
            <span className="num text-sm text-[var(--color-ink-500)]">
              ({t(`${filterCount}개 끔`, `${filterCount} muted`)})
            </span>
          )}
        </button>

        {advancedOpen && (
          <div className="mt-4 flex flex-col gap-4">
            <div>
              <p className="text-sm text-[var(--color-ink-500)]">
                {t("계정별 알림 (끄면 해당 계정 알림만 숨깁니다)", "Accounts (turn off to mute that account)")}
              </p>
              <div className="mt-2 flex flex-wrap gap-2">
                {accounts.map((acc) => {
                  const muted = mutedAccounts.includes(acc.index);
                  return (
                    <button
                      key={acc.index}
                      type="button"
                      aria-pressed={!muted}
                      onClick={() => onToggleMutedAccount(acc.index)}
                      className={cn(
                        "rounded-full border px-3 py-1 text-sm transition-colors",
                        muted
                          ? "border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)] text-[var(--color-ink-300)] line-through"
                          : "border-[var(--color-ok)] bg-[var(--color-ok)]/10 text-[var(--color-ok)] font-semibold",
                      )}
                    >
                      {accountName(acc)}
                    </button>
                  );
                })}
              </div>
            </div>

            <div>
              <p className="text-sm text-[var(--color-ink-500)]">
                {t("AI 에이전트별 알림", "AI agents")}
              </p>
              <div className="mt-2 flex flex-wrap gap-2">
                {AGENT_OPTIONS.map((ag) => {
                  const muted = mutedAgents.includes(ag.id);
                  return (
                    <button
                      key={ag.id}
                      type="button"
                      aria-pressed={!muted}
                      onClick={() => onToggleMutedAgent(ag.id)}
                      className={cn(
                        "rounded-full border px-3 py-1 text-sm transition-colors",
                        muted
                          ? "border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)] text-[var(--color-ink-300)] line-through"
                          : "border-[var(--color-ok)] bg-[var(--color-ok)]/10 text-[var(--color-ok)] font-semibold",
                      )}
                    >
                      {ag.label}
                    </button>
                  );
                })}
              </div>
            </div>
          </div>
        )}
      </div>
    </Section>
  );
}
