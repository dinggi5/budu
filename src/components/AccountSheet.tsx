// 계정 전환 · 이름 변경 · 새 계정 추가 시트.
// 같은 12단어 시드에서 HD 파생(m/44'/501'/n'/0')된 계정을 전환하거나 이름을 바꾸고 새 계정을 추가한다.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import { Check, Loader2, Pencil, Plus, X } from "lucide-react";
import { cn } from "@/lib/cn";
import { accountName, shortenAddress } from "@/lib/format";
import { t } from "@/lib/i18n";
import type { Account, WalletStatus } from "@/lib/types";
import { CloseButton, modalCard, modalOverlay, primaryBtn, PwInput, secondaryBtn } from "@/components/ui";
import { hairline, IconButton, ink, muted } from "@/components/win";

const ACCOUNT_LABEL_MAX = 24;

export function AccountSheet({
  accounts,
  active,
  suspended = false,
  onWalletChange,
  onClose,
}: {
  accounts: Account[];
  active: number;
  /** 결제 승인 시트 등 더 상위 모달이 위에 떠 있는가 — 그때는 뒤쪽 Esc 이벤트를 가로채지 않는다. */
  suspended?: boolean;
  onWalletChange: (status: WalletStatus) => void;
  onClose: () => void;
}) {
  const [busy, setBusy] = useState(false);
  // React 상태 반영 전 빠른 연타(Enter 더블 입력 등)가 중복 add_account 를 쏘지 않게 동기 가드.
  const busyRef = useRef(false);
  const [error, setError] = useState<string | null>(null);
  const dialogRef = useRef<HTMLElement>(null);

  // 인라인 이름 편집 상태
  const [editingIndex, setEditingIndex] = useState<number | null>(null);
  const [draft, setDraft] = useState("");
  const renameInput = useRef<HTMLInputElement>(null);

  // 새 계정 추가 상태
  const [adding, setAdding] = useState(false);
  const [pw, setPw] = useState("");

  useEffect(() => {
    dialogRef.current?.focus();
  }, []);

  useEffect(() => {
    if (editingIndex !== null) {
      renameInput.current?.focus();
      renameInput.current?.select();
    }
  }, [editingIndex]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (suspended || e.key !== "Escape" || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
      if (busyRef.current || busy) return;
      if (editingIndex !== null) {
        e.preventDefault();
        setEditingIndex(null);
        setError(null);
        return;
      }
      if (adding) {
        e.preventDefault();
        setAdding(false);
        setPw("");
        setError(null);
        return;
      }
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [suspended, editingIndex, adding, busy, onClose]);

  async function switchTo(index: number) {
    if (busyRef.current) return;
    if (index === active) {
      onClose();
      return;
    }
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      const next = await invoke<WalletStatus>("switch_account", { index });
      onWalletChange(next);
      onClose();
    } catch (e) {
      setError(String(e));
      busyRef.current = false;
      setBusy(false);
    }
  }

  function startRename(a: Account) {
    if (busyRef.current) return;
    setError(null);
    setAdding(false);
    setPw("");
    setDraft(a.label);
    setEditingIndex(a.index);
  }

  async function saveRename(index: number) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      const next = await invoke<WalletStatus>("rename_account", { index, label: draft });
      onWalletChange(next);
      setEditingIndex(null);
    } catch (e) {
      setError(String(e));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  async function addAccount() {
    if (busyRef.current || !pw) return;
    const password = pw;
    setPw(""); // KDF 대기(약 0.5초) 동안 평문 비밀번호를 입력칸·상태에 남기지 않는다.
    busyRef.current = true;
    setBusy(true);
    setError(null);
    try {
      const next = await invoke<WalletStatus>("add_account", { password });
      onWalletChange(next);
      onClose();
    } catch (e) {
      setError(String(e));
      busyRef.current = false;
      setBusy(false);
    }
  }

  return (
    <motion.div
      key="accounts"
      className={modalOverlay}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      onClick={(e) => {
        if (e.target === e.currentTarget && !busyRef.current) onClose();
      }}
    >
      <motion.section
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={t("계정 관리", "Accounts")}
        initial={{ opacity: 0, y: 10 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0, y: 6 }}
        transition={{ duration: 0.2, ease: [0.4, 0, 0.2, 1] }}
        className={cn(modalCard, "max-w-[400px] px-6 pt-6 pb-6 outline-none")}
      >
        <CloseButton onClose={() => !busyRef.current && onClose()} />
        <h2 className={cn("text-lg font-semibold", ink)}>{t("계정", "Accounts")}</h2>
        <p className={cn("mt-1 text-sm", muted)}>
          {t("계정을 전환하거나 이름을 바꿀 수 있습니다.", "Switch accounts or rename them.")}
        </p>

        <ul className="mt-4 max-h-[280px] overflow-y-auto -mx-2">
          {accounts.map((a) => {
            const isCurrent = a.index === active;
            const isEditing = editingIndex === a.index;
            const fallbackName = t(`계정 ${a.index + 1}`, `Account ${a.index + 1}`);
            return (
              <li
                key={a.index}
                className={cn("px-2 py-1.5 border-b last:border-b-0", hairline)}
              >
                {isEditing ? (
                  <div className="flex items-center gap-1.5 py-1">
                    <input
                      ref={renameInput}
                      value={draft}
                      maxLength={ACCOUNT_LABEL_MAX}
                      placeholder={fallbackName}
                      onChange={(e) => setDraft(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                        if (e.key === "Enter") void saveRename(a.index);
                        if (e.key === "Escape") {
                          e.preventDefault();
                          e.stopPropagation();
                          if (!busyRef.current) {
                            setEditingIndex(null);
                            setError(null);
                          }
                        }
                      }}
                      disabled={busy}
                      aria-label={t("계정 이름", "Account name")}
                      className={cn(
                        "min-w-0 flex-1 h-9 px-2.5 rounded-lg bg-transparent outline-none text-md",
                        "shadow-[inset_0_0_0_1.5px_var(--color-ok)]",
                        ink,
                      )}
                    />
                    <IconButton label={t("저장", "Save")} disabled={busy} onClick={() => void saveRename(a.index)}>
                      <Check size={15} />
                    </IconButton>
                    <IconButton
                      label={t("취소", "Cancel")}
                      disabled={busy}
                      onClick={() => {
                        setEditingIndex(null);
                        setError(null);
                      }}
                    >
                      <X size={15} />
                    </IconButton>
                  </div>
                ) : (
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void switchTo(a.index)}
                      className={cn(
                        "flex-1 min-w-0 flex items-center gap-2.5 rounded-[10px] px-2.5 py-2 text-left transition-colors duration-[var(--duration-fast)]",
                        isCurrent
                          ? "bg-[var(--color-ivory-200)] dark:bg-[var(--color-night-700)]"
                          : "hover:bg-[var(--color-ivory-200)]/70 dark:hover:bg-[var(--color-night-700)]/60",
                      )}
                    >
                      <span className="w-4 shrink-0 grid place-items-center">
                        {isCurrent && <Check size={14} className="text-[var(--color-ok)]" />}
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className={cn("block truncate text-md", isCurrent ? cn(ink, "font-semibold") : ink)}>
                          {accountName(a)}
                        </span>
                        <span className={cn("block font-mono text-sm truncate", muted)}>
                          {shortenAddress(a.address)}
                        </span>
                      </span>
                    </button>
                    <IconButton
                      label={t("이름 바꾸기", "Rename")}
                      disabled={busy}
                      onClick={() => startRename(a)}
                    >
                      <Pencil size={13} />
                    </IconButton>
                  </div>
                )}
              </li>
            );
          })}
        </ul>

        {error && <p className="mt-3 text-sm text-[var(--color-danger)] break-words">{error}</p>}

        <div className="mt-4 pt-4 border-t border-[var(--color-ivory-300)] dark:border-[var(--color-night-700)]">
          {adding ? (
            <div className="space-y-3">
              <p className={cn("text-sm leading-relaxed", muted)}>
                {t(
                  "같은 시드 12단어에서 새 솔라나 주소를 파생합니다. 비밀번호를 입력하십시오.",
                  "Derives a new Solana address from the same 12-word seed. Enter your password.",
                )}
              </p>
              <PwInput
                value={pw}
                onChange={setPw}
                placeholder={t("지갑 비밀번호", "Wallet password")}
                autoFocus
                disabled={busy}
                onEnter={() => void addAccount()}
              />
              <div className="grid grid-cols-2 gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setAdding(false);
                    setPw("");
                    setError(null);
                  }}
                  className={cn(secondaryBtn, "h-9")}
                >
                  {t("취소", "Cancel")}
                </button>
                <button
                  type="button"
                  disabled={busy || !pw}
                  onClick={() => void addAccount()}
                  className={cn(primaryBtn, "h-9 font-semibold")}
                >
                  {busy && <Loader2 size={14} className="animate-spin" />}
                  {t("계정 추가", "Add account")}
                </button>
              </div>
            </div>
          ) : (
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setEditingIndex(null);
                setError(null);
                setAdding(true);
              }}
              className={cn(secondaryBtn, "w-full h-9 px-4")}
            >
              <Plus size={14} />
              {t("새 계정 추가", "Add account")}
            </button>
          )}
        </div>
      </motion.section>
    </motion.div>
  );
}
