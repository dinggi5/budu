// 데이터 디렉터리 상태 훅 — 기본 내장 부산항 카탈로그 + 로컬 추가 파트너 JSON 병합.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  BUILTIN_DIRECTORY_PROVIDERS,
  type DirectoryDomainCheck,
  type DirectoryProvider,
} from "@/data/directory";
import { notifySync, useSync } from "./sync";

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
