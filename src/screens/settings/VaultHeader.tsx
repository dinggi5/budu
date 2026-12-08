// 연결된 Squads 금고 카드 머리 — 표시 이름 인라인 수정 + 새로고침 버튼.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Pencil, RotateCw, X } from "lucide-react";
import { cn } from "@/lib/cn";
import { t } from "@/lib/i18n";
import { inputBase } from "@/components/ui";
import type { VaultConfig } from "@/lib/vault";

export function VaultCardHeader({
  address,
  config,
  subtitle,
  loading,
  onRefresh,
  onRenamed,
  onError,
}: {
  address: string;
  config: VaultConfig;
  subtitle: string;
  loading: boolean;
  onRefresh: () => void;
  onRenamed: (next: VaultConfig) => void;
  onError: (msg: string) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(config.label);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setEditing(false);
    setDraft(config.label);
  }, [address, config.chain_id, config.multisig, config.spending_limit, config.label]);

  async function save() {
    if (saving) return;
    setSaving(true);
    onError("");
    try {
      const next = await invoke<VaultConfig>("rename_vault", {
        label: draft,
        expectedChainId: config.chain_id,
        expectedMultisig: config.multisig,
        expectedSpendingLimit: config.spending_limit,
        expectedWallet: address,
      });
      setEditing(false);
      onRenamed(next);
    } catch (e) {
      onError(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="flex items-start justify-between gap-3">
      <div className="min-w-0 flex-1">
        {editing ? (
          <div className="flex items-center gap-1.5">
            <input
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void save();
                if (e.key === "Escape") {
                  setEditing(false);
                  setDraft(config.label);
                }
              }}
              placeholder={t("연결된 회사 금고", "Connected company vault")}
              aria-label={t("금고 이름", "Vault label")}
              maxLength={48}
              autoFocus
              disabled={saving}
              className={cn(inputBase, "h-8 text-sm flex-1 min-w-0")}
            />
            <button
              type="button"
              disabled={saving}
              onClick={() => void save()}
              aria-label={t("이름 저장", "Save label")}
              className="p-1.5 rounded-full text-[var(--color-ok)] hover:bg-[var(--color-ivory-100)] dark:hover:bg-[var(--color-night-900)] disabled:opacity-50"
            >
              <Check size={14} />
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={() => {
                setEditing(false);
                setDraft(config.label);
              }}
              aria-label={t("수정 취소", "Cancel rename")}
              className="p-1.5 rounded-full text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)]"
            >
              <X size={14} />
            </button>
          </div>
        ) : (
          <div className="flex items-center gap-1.5 min-w-0">
            <p className="text-md font-semibold truncate">
              {config.label || t("연결된 회사 금고", "Connected company vault")}
            </p>
            <button
              type="button"
              onClick={() => {
                setDraft(config.label);
                setEditing(true);
              }}
              aria-label={t("금고 이름 수정", "Rename vault")}
              title={t("금고 이름 수정", "Rename vault")}
              className="p-1 rounded-full text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)] shrink-0"
            >
              <Pencil size={12} />
            </button>
          </div>
        )}
        <p className="mt-0.5 text-sm text-[var(--color-ink-500)]">{subtitle}</p>
      </div>
      <button
        type="button"
        onClick={onRefresh}
        disabled={loading}
        aria-label={t("금고 상태 새로고침", "Refresh vault status")}
        className="p-1.5 rounded-full text-[var(--color-ink-500)] hover:text-[var(--color-ink-900)] dark:hover:text-[var(--color-night-ink)] shrink-0"
      >
        <RotateCw size={14} className={cn(loading && "animate-spin")} />
      </button>
    </div>
  );
}
