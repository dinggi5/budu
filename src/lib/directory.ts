// 데이터 디렉터리 상태 훅 — 기본 내장 부산항 카탈로그 + 로컬 추가 파트너 JSON 병합.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  BUILTIN_DIRECTORY_PROVIDERS,
  type BillingMode,
  type DirectoryDomainCheck,
  type DirectoryProvider,
} from "@/data/directory";
import { t } from "./i18n";
import { notifySync, useSync } from "./sync";

export function freshLabel(secs: number): string {
  if (!secs) return t("실시간", "Live");
  if (secs >= 3600) {
    const h = Math.round(secs / 3600);
    return t(`${h}시간 캐시`, `${h}h cache`);
  }
  const m = Math.max(1, Math.round(secs / 60));
  return t(`${m}분 캐시`, `${m}m cache`);
}

export function isZeroUsdc(price?: string | null): boolean {
  const s = String(price ?? "").trim().replace(/^\$/, "").trim();
  return /^0+(?:\.0+)?$/.test(s);
}

export function billingLabel(mode: BillingMode, priceUsdc?: string): string {
  if (mode === "public_raw_paid") {
    return t("공공 원본 · 유료", "Public raw · Paid");
  }
  if (mode === "public_raw_free") {
    if (priceUsdc !== undefined && !isZeroUsdc(priceUsdc)) {
      return t("공공 원본 · 유료", "Public raw · Paid");
    }
    return t("공공 원본 · 무료", "Public raw · Free");
  }
  if (mode === "processed_brief") return t("가공 브리핑", "Processed brief");
  return t("민간 파트너 API", "Partner API");
}

export function domainCheckMessage(c: DirectoryDomainCheck): string {
  const map: Record<string, string> = {
    ok: t(`확인됨 — «${c.name}» 도메인 파일에 이 주소가 등록되어 있습니다.`, `Verified — «${c.name}» lists this address.`),
    redirect: t("도메인 주소가 리다이렉트되어 확인하지 못했습니다.", "Redirect blocked during verification."),
    missing: t("해당 도메인에 /.well-known/budu.json 파일이 없습니다.", "No /.well-known/budu.json found on that domain."),
    format: t("도메인 인증 파일 형식이 올바르지 않습니다.", "Domain file format is invalid."),
    wallet: t("도메인 파일에 이 공급사의 현재 수취 주소가 없습니다.", "This payout address is not listed in the domain file."),
    unreachable: t("도메인에 연결하지 못했습니다.", "Couldn't reach the domain."),
  };
  return map[c.state] ?? c.state;
}

export type DirectoryState = {
  providers: DirectoryProvider[];
  ports: { portCode: string; countryCode: string; label: string; labelEn: string }[];
  error: string | null;
  importPartner: (rawJson: string) => Promise<string | null>;
  removePartner: (id: string) => Promise<string | null>;
  verifyDomain: (domain: string, wallet: string) => Promise<DirectoryDomainCheck>;
};

export function useDirectory(): DirectoryState {
  const [custom, setCustom] = useState<DirectoryProvider[]>([]);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);

  const reload = useCallback(() => {
    const req = ++seq.current;
    invoke<{ providers: DirectoryProvider[]; error: string | null }>("get_custom_directory")
      .then((res) => {
        if (seq.current !== req) return;
        setCustom(res.providers ?? []);
        setError(res.error ?? null);
      })
      .catch((e) => {
        if (seq.current !== req) return;
        setError(String(e));
      });
  }, []);

  useEffect(() => {
    reload();
  }, [reload]);

  useSync(reload);

  const providers = useMemo(() => {
    const map = new Map<string, DirectoryProvider>();
    for (const p of BUILTIN_DIRECTORY_PROVIDERS) map.set(p.id, p);
    for (const p of custom) {
      if (!map.has(p.id)) map.set(p.id, { ...p, builtin: false });
    }
    return [...map.values()];
  }, [custom]);

  const ports = useMemo(() => {
    const seen = new Map<string, { portCode: string; countryCode: string; label: string; labelEn: string }>();
    for (const p of providers) {
      if (!seen.has(p.port_code)) {
        seen.set(p.port_code, {
          portCode: p.port_code,
          countryCode: p.country_code,
          label: p.port_label,
          labelEn: p.port_label_en || p.port_label,
        });
      }
    }
    return [...seen.values()];
  }, [providers]);

  const importPartner = useCallback(async (rawJson: string): Promise<string | null> => {
    try {
      const next = await invoke<DirectoryProvider[]>("import_directory_partner", { rawJson });
      setCustom(next);
      setError(null);
      notifySync();
      return null;
    } catch (e) {
      return String(e);
    }
  }, []);

  const removePartner = useCallback(async (id: string): Promise<string | null> => {
    try {
      const next = await invoke<DirectoryProvider[]>("remove_directory_partner", { id });
      setCustom(next);
      setError(null);
      notifySync();
      return null;
    } catch (e) {
      return String(e);
    }
  }, []);

  const verifyDomain = useCallback(async (domain: string, wallet: string): Promise<DirectoryDomainCheck> => {
    return invoke<DirectoryDomainCheck>("verify_directory_domain", { domain, wallet });
  }, []);

  return { providers, ports, error, importPartner, removePartner, verifyDomain };
}
