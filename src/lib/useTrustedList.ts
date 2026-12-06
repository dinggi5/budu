// 화이트리스트 목록 — 저장된 네트워크의 주소들. 넣고 빼기는 즉시 반영된다(설정 «저장하기» 와 무관).
// 읽기 실패를 빈 목록으로 숨기지 않고, 동기화 이벤트가 오면 같은 체인이라도 다시 읽는다.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { withUnlock } from "@/lib/sealUnlock";
import { notifySync, useSync } from "@/lib/sync";

export function useTrustedList(savedChain: number | undefined) {
  const [trusted, setTrusted] = useState<string[] | null>(null);
  const [trustedError, setTrustedError] = useState<string | null>(null);
  const [trustedChain, setTrustedChain] = useState<number | null>(null);
  const seq = useRef(0);

  const reload = useCallback(() => {
    const req = ++seq.current;
    setTrustedError(null);
    invoke<{ chain_id: number; addrs: string[] }>("get_trusted_addrs")
      .then((r) => {
        if (seq.current !== req) return;
        setTrustedChain(r.chain_id);
        setTrusted(r.addrs);
        setTrustedError(null);
      })
      .catch((e) => {
        if (seq.current !== req) return;
        setTrustedError(String(e));
      });
  }, []);

  useEffect(() => {
    setTrusted(null);
    setTrustedError(null);
    reload();
  }, [savedChain, reload]);

  useSync(reload);

  async function revokeTrusted(addr: string): Promise<string | null> {
    try {
      await withUnlock(() => invoke("remove_trusted_addr", { to: addr, chainId: trustedChain ?? savedChain }));
      setTrusted((prev) => (prev ? prev.filter((a) => a !== addr) : prev));
      notifySync();
      return null;
    } catch (e) {
      return String(e);
    }
  }

  async function addTrusted(addr: string): Promise<string | null> {
    const a = addr.trim();
    try {
      await withUnlock(() => invoke("add_trusted_addr", { to: a, chainId: trustedChain ?? savedChain }));
      setTrusted((prev) => (prev && !prev.includes(a) ? [...prev, a] : prev));
      notifySync();
      return null;
    } catch (e) {
      return String(e);
    }
  }

  return { trusted, trustedError, reload, revokeTrusted, addTrusted };
}
