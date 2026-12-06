// 작업 별명 — AI가 붙인 작업 이름표는 예산 판정의 열쇠라 그대로 두고, 사람이 읽는 이름만 따로 단다(src-tauri/src/job_names.rs).
//
// 체인별로 캐시를 분리하고, 일반 객체 프로토타입 속성(`toString` · `constructor` 등)과 겹치지 않게 자체 속성만 읽는다.

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useChain } from "./chain";
import { notifySync, useSync } from "./sync";

type Names = Record<string, string>;

const cacheByChain = new Map<number, Names>();
const seqByChain = new Map<number, number>();
const subs = new Set<() => void>();

function sanitizeNames(raw: unknown): Names {
  const clean: Names = Object.create(null);
  if (raw && typeof raw === "object") {
    for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
      if (typeof v === "string" && v.trim()) clean[k] = v;
    }
  }
  return clean;
}

function setForChain(chainId: number, next: Names) {
  cacheByChain.set(chainId, sanitizeNames(next));
  for (const f of subs) f();
}

export function reloadJobNames(chainId?: number): void {
  const key = chainId ?? 0;
  const req = (seqByChain.get(key) ?? 0) + 1;
  seqByChain.set(key, req);
  invoke<Names>("get_job_names")
    .then((next) => {
      if (seqByChain.get(key) !== req) return;
      setForChain(key, next);
    })
    .catch(() => {});
}

/** 별명을 바꾼다 — 빈 값이면 AI가 붙인 이름표로 돌아간다. 실패는 부르는 쪽이 보여 준다. */
export async function renameJob(job: string, name: string, chainId?: number): Promise<void> {
  const next = await invoke<Names>("rename_job", { job, name });
  if (chainId !== undefined) setForChain(chainId, next);
  else {
    for (const key of cacheByChain.keys()) setForChain(key, next);
  }
  notifySync();
}

function ownName(map: Names, key: string): string | undefined {
  return Object.prototype.hasOwnProperty.call(map, key) && typeof map[key] === "string" ? map[key] : undefined;
}

/** 별명 표를 구독한다. `label(job)` = 보일 이름(별명이 없으면 이름표 그대로). */
export function useJobNames(): {
  label: (job: string) => string;
  renamed: (job: string) => boolean;
  /** 다른 작업의 별명이 이 이름표와 같다 — 승인 시트에서 «이어지는 작업» 으로 잘못 읽지 않게. */
  collides: (job: string) => boolean;
} {
  const chain = useChain();
  const [, bump] = useState(0);
  const reload = useCallback(() => reloadJobNames(chain.id), [chain.id]);

  useEffect(() => {
    const onChange = () => bump((x) => x + 1);
    subs.add(onChange);
    reload();
    return () => {
      subs.delete(onChange);
    };
  }, [reload]);

  useSync(reload);
  const n = cacheByChain.get(chain.id) ?? (Object.create(null) as Names);
  return {
    label: (job: string) => ownName(n, job.trim()) || job,
    renamed: (job: string) => !!ownName(n, job.trim()),
    collides: (job: string) => {
      const target = job.trim();
      return Object.entries(n).some(([k, v]) => k !== target && v === target);
    },
  };
}
