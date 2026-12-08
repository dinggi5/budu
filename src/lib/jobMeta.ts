// 프로젝트 무역 참조 정보(선박명 · 항차 · B/L 번호 · 프로젝트 코드) 구독·저장 훅.

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useChain } from "./chain";
import { notifySync, useSync } from "./sync";

export type JobTradeMeta = {
  vessel: string;
  voyage: string;
  bl_no: string;
  project_code: string;
};

type MetaMap = Record<string, JobTradeMeta>;

const EMPTY_META: JobTradeMeta = { vessel: "", voyage: "", bl_no: "", project_code: "" };
const cacheByChain = new Map<number, MetaMap>();
const seqByChain = new Map<number, number>();
const subs = new Set<() => void>();

function sanitizeMap(raw: unknown): MetaMap {
  const clean: MetaMap = Object.create(null);
  if (raw && typeof raw === "object") {
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      if (v && typeof v === "object") {
        const rec = v as Partial<JobTradeMeta>;
        clean[k] = {
          vessel: typeof rec.vessel === "string" ? rec.vessel : "",
          voyage: typeof rec.voyage === "string" ? rec.voyage : "",
          bl_no: typeof rec.bl_no === "string" ? rec.bl_no : "",
          project_code: typeof rec.project_code === "string" ? rec.project_code : "",
        };
      }
    }
  }
  return clean;
}

function setForChain(chainId: number, next: MetaMap) {
  cacheByChain.set(chainId, sanitizeMap(next));
  for (const fn of subs) fn();
}

export function reloadJobMeta(chainId?: number): void {
  const key = chainId ?? 0;
  const req = (seqByChain.get(key) ?? 0) + 1;
  seqByChain.set(key, req);
  invoke<MetaMap>("get_job_meta", chainId !== undefined ? { chainId } : {})
    .then((next) => {
      if (seqByChain.get(key) !== req) return;
      setForChain(key, next);
    })
    .catch(() => {});
}

export async function saveJobMeta(job: string, meta: JobTradeMeta, chainId?: number): Promise<void> {
  const next = await invoke<MetaMap>("set_job_meta", {
    job,
    vessel: meta.vessel,
    voyage: meta.voyage,
    blNo: meta.bl_no,
    projectCode: meta.project_code,
    ...(chainId !== undefined ? { chainId } : {}),
  });
  if (chainId !== undefined) setForChain(chainId, next);
  else {
    for (const key of cacheByChain.keys()) setForChain(key, next);
  }
  notifySync();
}

export function useJobMeta(): {
  get: (job: string) => JobTradeMeta;
  hasAny: (job: string) => boolean;
} {
  const chain = useChain();
  const [, bump] = useState(0);
  const reload = useCallback(() => reloadJobMeta(chain.id), [chain.id]);

  useEffect(() => {
    const onChange = () => bump((x) => x + 1);
    subs.add(onChange);
    reload();
    return () => {
      subs.delete(onChange);
    };
  }, [reload]);

  useSync(reload);
  const map = cacheByChain.get(chain.id) ?? (Object.create(null) as MetaMap);
  const read = (job: string): JobTradeMeta => {
    const key = job.trim();
    return Object.prototype.hasOwnProperty.call(map, key) ? map[key] : EMPTY_META;
  };
  return {
    get: read,
    hasAny: (job: string) => {
      const m = read(job);
      return Boolean(m.vessel || m.voyage || m.bl_no || m.project_code);
    },
  };
}
