// 무역 경비 정산서 및 회계·ERP(더존 · QuickBooks · CargoWise · 인쇄/PDF) 내보내기 모달.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { Check, Download } from "lucide-react";
import { cn } from "@/lib/cn";
import { useChain } from "@/lib/chain";
import { t } from "@/lib/i18n";
import { MASK, usePrivacy } from "@/lib/privacy";
import { useFocusTrap } from "@/lib/useFocusTrap";
import { CloseButton, inputBase, modalCard, modalOverlay, primaryBtn, secondaryBtn } from "@/components/ui";
import { ink, muted, sunken } from "@/components/win";

type ExportFormat =
  | "budu-csv"
  | "statement-html"
  | "douzone-csv"
  | "quickbooks-csv"
  | "cargowise-csv"
  | "cargowise-json";
type GroupBy = "project" | "bl_no" | "vessel" | "voyage" | "project_code";
type FxCurrency = "KRW" | "USD";
type FxMode = "none" | FxCurrency;
type FxSource = "coingecko" | "manual";

type FiatView = {
  currency: "OFF" | "KRW" | "USD";
  status: string;
  usdc: number | null;
};

type TradeExportResult = {
  path: string;
  format: string;
  rows: number;
  groups: number;
  total_usdc: string;
  total_fiat: string | null;
  fx_currency: string | null;
};

const RATE_DECIMAL_RE = /^\d+(?:\.\d{1,6})?$/;

function isValidRateText(raw: string): boolean {
  const s = raw.trim();
  if (!RATE_DECIMAL_RE.test(s)) return false;
  return Number(s) > 0 && Number(s) <= 10_000_000;
}

const FORMAT_OPTIONS: { id: ExportFormat; ko: string; en: string; descKo: string; descEn: string }[] = [
  {
    id: "statement-html",
    ko: "경리 제출용 인쇄·PDF 정산서 (HTML)",
    en: "Printable / PDF Expense Statement (HTML)",
    descKo: "회사 신원 · 항차/B/L 소계 · 온체인 검증 링크 포함 A4 인쇄본",
    descEn: "A4 print/PDF report with company identity, trade subtotals & verify links",
  },
  {
    id: "budu-csv",
    ko: "부두 표준 무역 정산서 (CSV)",
    en: "Budu Trade Expense Statement (CSV)",
    descKo: "엑셀 호환 UTF-8 BOM · 선박/항차/B/L · 원천 API 해시 · 검증 링크",
    descEn: "Excel-ready UTF-8 BOM CSV with trade refs, source hashes & verify URLs",
  },
  {
    id: "douzone-csv",
    ko: "더존 SmartA / WEHAGO 전표 (CSV)",
    en: "Douzone SmartA / WEHAGO Voucher (CSV)",
    descKo: "차변(3)·대변(4) 복식 전표 · 전표번호 그룹 묶기 · 프로젝트 코드",
    descEn: "Korean double-entry journal CSV grouped by slip number",
  },
  {
    id: "quickbooks-csv",
    ko: "QuickBooks Online 전표 (CSV)",
    en: "QuickBooks Online Journal (CSV)",
    descKo: "Debits/Credits 복식 전표 · Class(선박/항차) · Location(프로젝트 코드)",
    descEn: "Balanced Debits/Credits journal with Class and Location mapping",
  },
  {
    id: "cargowise-csv",
    ko: "CargoWise AP Charge 전표 (CSV)",
    en: "CargoWise AP Charge Export (CSV)",
    descKo: "JobNumber · Project · Vessel · Voyage · BillOfLading 규격",
    descEn: "Maritime job costing CSV with Project, Vessel, Voyage & B/L columns",
  },
  {
    id: "cargowise-json",
    ko: "CargoWise AP Charge 전표 (JSON)",
    en: "CargoWise AP Charge Export (JSON)",
    descKo: "API/ERP 자동 연계용 구조화 JSON (회사 LEI · 환율 · 증빙 포함)",
    descEn: "Structured JSON for ERP import with LEI, FX & audit proofs",
  },
];

export function ExportReportSheet({
  open,
  suspended,
  job,
  jobTitle,
  onClose,
}: {
  open: boolean;
  suspended?: boolean;
  /** null 이면 전체 프로젝트 일괄 내보내기. */
  job: string | null;
  jobTitle?: string;
  onClose: () => void;
}) {
  const chain = useChain();
  const { hideBalances } = usePrivacy();
  const [format, setFormat] = useState<ExportFormat>("statement-html");
  const [groupBy, setGroupBy] = useState<GroupBy>("bl_no");
  const [fxMode, setFxMode] = useState<FxMode>("none");
  const [fxRates, setFxRates] = useState<Record<FxCurrency, string>>({ KRW: "", USD: "" });
  const [fxSources, setFxSources] = useState<Record<FxCurrency, FxSource>>({ KRW: "manual", USD: "manual" });
  const [debitAccount, setDebitAccount] = useState("");
  const [creditAccount, setCreditAccount] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [done, setDone] = useState<TradeExportResult | null>(null);
  const dialogRef = useRef<HTMLDivElement>(null);
  const userTouchedFx = useRef(false);

  useFocusTrap(dialogRef, open && !suspended);

  useEffect(() => {
    if (!open) return;
    userTouchedFx.current = false;
    setErr(null);
    setDone(null);
    setGroupBy(job ? "project" : "bl_no");
    setFxMode("none");
    setFxRates({ KRW: "", USD: "" });
    setFxSources({ KRW: "manual", USD: "manual" });

    // 표시 통화가 켜져 있는 메인넷이면 캐시된 참고 시세를 자동 제안한다(사용자가 먼저 손댄 경우 덮어쓰지 않음).
    let alive = true;
    invoke<FiatView>("get_fiat")
      .then((f) => {
        if (!alive || userTouchedFx.current) return;
        if (f.status === "ok" && f.usdc != null && (f.currency === "KRW" || f.currency === "USD")) {
          const cur: FxCurrency = f.currency;
          const formatted =
            cur === "KRW"
              ? String(Math.round(f.usdc * 100) / 100)
              : String(Math.round(f.usdc * 10000) / 10000);
          setFxMode(cur);
          setFxRates((prev) => ({ ...prev, [cur]: formatted }));
          setFxSources((prev) => ({ ...prev, [cur]: "coingecko" }));
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [open, job, chain.id]);

  useEffect(() => {
    if (!open || suspended) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, suspended, busy, onClose]);

  if (!open) return null;

  const showAccounts = format === "douzone-csv" || format === "quickbooks-csv";
  const activeRate = fxMode === "none" ? "" : fxRates[fxMode];
  const activeSource: FxSource = fxMode === "none" ? "manual" : fxSources[fxMode];
  const fxReady = fxMode === "none" || isValidRateText(activeRate);

  async function runExport() {
    if (busy) return;
    if (!fxReady) {
      setErr(t("선택한 통화의 유효한 환율(소수 6자리 이하 양수)을 입력해 주세요.", "Enter a valid positive exchange rate (up to 6 decimals) for the selected currency."));
      return;
    }
    setBusy(true);
    setErr(null);
    setDone(null);
    try {
      const res = await invoke<TradeExportResult>("export_trade_report", {
        req: {
          job: job ?? null,
          format,
          group_by: groupBy,
          fx_currency: fxMode === "none" ? null : fxMode,
          fx_rate: fxMode === "none" ? null : activeRate.trim(),
          fx_source: fxMode === "none" ? null : activeSource,
          debit_account: debitAccount.trim() || null,
          credit_account: creditAccount.trim() || null,
        },
      });
      setDone(res);
      revealItemInDir(res.path).catch(() => {});
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className={modalOverlay} onMouseDown={(e) => e.target === e.currentTarget && !busy && onClose()}>
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-label={t("무역 경비 정산서 및 ERP 전표 내보내기", "Export trade expense statement & ERP vouchers")}
        className={cn(modalCard, "max-w-lg p-6")}
      >
        <CloseButton onClose={() => !busy && onClose()} />
        <h2 className={cn("text-lg font-semibold pr-8", ink)}>
          {t("정산서 · 회계 전표 내보내기", "Export statements & ERP vouchers")}
        </h2>
        <p className={cn("mt-1 text-sm", muted)}>
          {job
            ? t(`범위: «${jobTitle || job}» 프로젝트 정산 완료 내역`, `Scope: settled payments in «${jobTitle || job}»`)
            : t("범위: 활성 계정의 전체 프로젝트 정산 완료 내역 일괄", "Scope: all settled payments across projects")}
        </p>

        <div className="mt-4 space-y-4">
          {/* 출력 포맷 */}
          <div>
            <div className={cn("text-sm font-semibold mb-1.5", ink)}>{t("출력 형식", "Format")}</div>
            <div className="flex flex-col gap-1.5">
              {FORMAT_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  aria-pressed={format === opt.id}
                  onClick={() => setFormat(opt.id)}
                  className={cn(
                    "w-full text-left rounded-[10px] px-3 py-2 transition-colors",
                    format === opt.id
                      ? "bg-[var(--color-ivory-300)]/80 dark:bg-[var(--color-night-600)]"
                      : "bg-[var(--color-ivory-200)]/45 dark:bg-[var(--color-night-700)]/40 hover:bg-[var(--color-ivory-200)] dark:hover:bg-[var(--color-night-700)]",
                  )}
                >
                  <div className={cn("text-md font-semibold", ink)}>{t(opt.ko, opt.en)}</div>
                  <div className={cn("text-sm", muted)}>{t(opt.descKo, opt.descEn)}</div>
                </button>
              ))}
            </div>
          </div>

          {/* 묶기 기준 + 환율 환산 (통화별 환율 독립 보관) */}
          <div className="grid grid-cols-1 min-[480px]:grid-cols-2 gap-3">
            <label className="block">
              <span className={cn("block text-sm font-semibold mb-1", ink)}>{t("묶기 기준", "Group by")}</span>
              <select
                value={groupBy}
                onChange={(e) => setGroupBy(e.target.value as GroupBy)}
                className={cn(inputBase, "h-9 text-sm")}
              >
                <option value="project">{t("프로젝트별", "Project")}</option>
                <option value="bl_no">{t("B/L 번호별", "B/L number")}</option>
                <option value="vessel">{t("선박별", "Vessel")}</option>
                <option value="voyage">{t("항차별", "Voyage")}</option>
                <option value="project_code">{t("프로젝트 코드별", "Project code")}</option>
              </select>
            </label>
            <label className="block">
              <span className={cn("block text-sm font-semibold mb-1", ink)}>{t("환율 환산", "FX conversion")}</span>
              <select
                value={fxMode}
                onChange={(e) => {
                  userTouchedFx.current = true;
                  setErr(null);
                  setFxMode(e.target.value as FxMode);
                }}
                className={cn(inputBase, "h-9 text-sm")}
              >
                <option value="none">{t("USDC 전용 (환산 안 함)", "USDC only")}</option>
                <option value="KRW">{t("원화 (KRW)", "KRW (₩)")}</option>
                <option value="USD">{t("달러 (USD)", "USD ($)")}</option>
              </select>
            </label>
          </div>

          {fxMode !== "none" && (
            <label className="block">
              <span className={cn("block text-sm mb-1", muted)}>
                {t(`1 USDC 당 적용 환율 (${fxMode})`, `Rate per 1 USDC (${fxMode})`)}
                {activeSource === "coingecko" ? t(" · 표시 통화 참고 시세 자동 반영", " · prefilled from Display Currency") : ""}
              </span>
              <input
                value={activeRate}
                onChange={(e) => {
                  userTouchedFx.current = true;
                  const val = e.target.value;
                  setFxRates((prev) => ({ ...prev, [fxMode]: val }));
                  setFxSources((prev) => ({ ...prev, [fxMode]: "manual" }));
                }}
                placeholder={fxMode === "KRW" ? "1420" : "1.00"}
                inputMode="decimal"
                className={cn(inputBase, "h-9 text-sm font-mono")}
              />
            </label>
          )}

          {showAccounts && (
            <div className="grid grid-cols-1 min-[480px]:grid-cols-2 gap-3">
              <label className="block">
                <span className={cn("block text-sm mb-1", muted)}>{t("차변 계정 (선택)", "Debit account (optional)")}</span>
                <input
                  value={debitAccount}
                  onChange={(e) => setDebitAccount(e.target.value)}
                  placeholder={format === "douzone-csv" ? "83100 지급수수료" : "Maritime Data & API Fees"}
                  className={cn(inputBase, "h-9 text-sm")}
                />
              </label>
              <label className="block">
                <span className={cn("block text-sm mb-1", muted)}>{t("대변 계정 (선택)", "Credit account (optional)")}</span>
                <input
                  value={creditAccount}
                  onChange={(e) => setCreditAccount(e.target.value)}
                  placeholder={format === "douzone-csv" ? "10300 보통예금(USDC)" : "Solana USDC Operating Wallet"}
                  className={cn(inputBase, "h-9 text-sm")}
                />
              </label>
            </div>
          )}

          {done && (
            <div className={cn("rounded-[10px] p-3 text-sm space-y-1", sunken)}>
              <div className="flex items-center gap-1.5 font-semibold text-[var(--color-ok)]">
                <Check size={14} />
                {t(
                  `다운로드 폴더에 저장했습니다 (${done.rows}건 · ${done.groups}개 묶음 · ${hideBalances ? MASK : `${done.total_usdc} USDC`})`,
                  `Saved to Downloads (${done.rows} rows · ${done.groups} groups · ${hideBalances ? MASK : `${done.total_usdc} USDC`})`,
                )}
              </div>
              {format === "statement-html" && (
                <p className={muted}>
                  {t("저장된 HTML 파일을 브라우저로 열어 «인쇄 / PDF 저장» 을 누르면 A4 정산서로 제출할 수 있습니다.", "Open the saved HTML file in your browser and click Print / Save as PDF.")}
                </p>
              )}
            </div>
          )}

          {err && <p className="text-sm text-[var(--color-danger)] break-words">{err}</p>}
        </div>

        <div className="mt-5 flex items-center justify-end gap-2">
          <button type="button" onClick={onClose} disabled={busy} className={cn(secondaryBtn, "px-4")}>
            {t("닫기", "Close")}
          </button>
          <button
            type="button"
            onClick={() => void runExport()}
            disabled={busy || !fxReady}
            className={cn(primaryBtn, "w-auto px-5")}
          >
            <Download size={14} />
            {busy ? t("생성 중…", "Exporting…") : t("내보내기", "Export")}
          </button>
        </div>
      </div>
    </div>
  );
}
