// 화이트리스트 목록 — 저장된 네트워크의 주소들. 넣고 빼기는 즉시 반영된다(설정 «저장하기» 와 무관).

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { withUnlock } from "@/lib/sealUnlock";

export function useTrustedList(savedChain: number | undefined) {
  // 화이트리스트 주소 목록 — null=로딩 중. 추가·철회는 즉시 반영(저장 버튼과 무관).
  const [trusted, setTrusted] = useState<string[] | null>(null);
  // 그 목록을 읽은 체인 — 추가·빼기는 이 체인을 실어 보낸다(백엔드가 지금 체인과 다르면 거절).
  const [trustedChain, setTrustedChain] = useState<number | null>(null);

  // 화이트리스트는 체인별 — 저장된 네트워크가 바뀌면(이 창의 저장이든 다른 창이든) 다시 읽는다.
  useEffect(() => {
    let live = true; // 네트워크가 연달아 바뀌면 늦게 온 옛 목록을 버린다
    setTrusted(null);
    invoke<{ chain_id: number; addrs: string[] }>("get_trusted_addrs")
      .then((r) => {
        if (!live) return;
        setTrustedChain(r.chain_id);
        setTrusted(r.addrs);
      })
      .catch(() => live && setTrusted([]));
    return () => {
      live = false;
    };
  }, [savedChain]);

  async function revokeTrusted(addr: string) {
    try {
      await withUnlock(() => invoke("remove_trusted_addr", { to: addr, chainId: trustedChain ?? savedChain }));
      setTrusted((prev) => (prev ? prev.filter((a) => a !== addr) : prev));
    } catch {
      /* 철회 실패는 목록 유지 — 다음 시도에서 다시 */
    }
  }

  // 직접 추가 — 검증(32바이트 base58)은 백엔드가 한다. 실패하면 이유를 그대로 돌려준다.
  async function addTrusted(addr: string): Promise<string | null> {
    const a = addr.trim();
    try {
      await withUnlock(() => invoke("add_trusted_addr", { to: a, chainId: trustedChain ?? savedChain }));
      setTrusted((prev) => (prev && !prev.includes(a) ? [...prev, a] : prev));
      return null;
    } catch (e) {
      return String(e);
    }
  }

  return { trusted, revokeTrusted, addTrusted };
}
