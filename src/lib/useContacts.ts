// 거래처 주소록 — 저장된 네트워크의 주소와 이름표(별칭·회사), 자동 승인 여부. 고치기는 즉시 반영된다(설정 «저장하기» 와 무관).
// 자동 승인을 켜고 끄는 일은 화이트리스트를 고치는 일이라, 잠겨 있으면 비밀번호부터 묻는다(`withUnlock`).
// 읽기 실패를 빈 목록으로 숨기지 않고, 동기화 이벤트가 오면 같은 체인이라도 다시 읽는다.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { withUnlock } from "@/lib/sealUnlock";
import { notifySync, useSync } from "@/lib/sync";

export type Contact = {
  addr: string;
  /** 별칭 — 없으면 빈 문자열. */
  name: string;
  /** 회사(폴더) — 없으면 빈 문자열. */
  company: string;
  /** 화이트리스트에 있다 = 자율 결제가 비밀번호 없이 승인될 수 있는 주소. */
  auto: boolean;
};

/** `auto` 를 비우면 자동 승인은 지금 그대로 둔다. */
export type ContactDraft = { addr: string; name: string; company: string; auto?: boolean };

/** 고치는 함수는 모두 실패 문구(성공이면 null)를 돌려준다. */
export type Contacts = {
  list: Contact[] | null;
  /** 현재 `list` 를 읽어 온 체인 ID — 화면 체인과 일치할 때만 변경 버튼을 활성화한다. */
  chainId: number | null;
  error: string | null;
  reload: () => void;
  save: (c: ContactDraft, targetChainId?: number) => Promise<string | null>;
  setAuto: (addr: string, on: boolean, targetChainId?: number) => Promise<string | null>;
  remove: (addr: string, targetChainId?: number) => Promise<string | null>;
  renameCompany: (from: string, to: string, targetChainId?: number) => Promise<string | null>;
};

export function useContacts(savedChain: number | undefined): Contacts {
  const [list, setList] = useState<Contact[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  // 목록을 읽은 체인 — 고칠 때 실어 보내, 그 사이 네트워크가 바뀌었으면 백엔드가 거절한다.
  const [chain, setChain] = useState<number | null>(null);
  const seq = useRef(0);

  const reload = useCallback(() => {
    const req = ++seq.current;
    invoke<{ chain_id: number; entries: Contact[]; error: string | null }>("get_contacts")
      .then((r) => {
        if (seq.current !== req) return;
        setChain(r.chain_id);
        setList(r.entries);
        setError(r.error);
      })
      .catch((e) => {
        if (seq.current !== req) return;
        setError(String(e));
      });
  }, []);

  useEffect(() => {
    setList(null);
    setChain(null);
    setError(null);
    reload();
  }, [savedChain, reload]);

  useSync(reload);

  // 실패해도 다시 읽는다 — 지우기는 자동 승인부터 빼므로, 뒤 걸음이 실패했어도 화면이 그 상태를 보여야 한다.
  // 사용자가 클릭한 시점의 체인 ID(`targetChainId`)를 잠금 해제 재시도까지 고정한다.
  async function run(cmd: string, args: Record<string, unknown>, targetChainId?: number): Promise<string | null> {
    const reqChainId = targetChainId ?? chain ?? savedChain;
    try {
      await withUnlock(() => invoke(cmd, { ...args, chainId: reqChainId }));
      return null;
    } catch (e) {
      return String(e);
    } finally {
      reload();
      notifySync();
    }
  }

  return {
    list,
    chainId: chain,
    error,
    reload,
    save: (c, targetChainId) =>
      run("save_contact", { addr: c.addr.trim(), name: c.name, company: c.company, auto: c.auto ?? null }, targetChainId),
    setAuto: (addr, on, targetChainId) => run("set_contact_auto", { addr, on }, targetChainId),
    remove: (addr, targetChainId) => run("remove_contact", { addr }, targetChainId),
    renameCompany: (from, to, targetChainId) => run("rename_contact_company", { from, to }, targetChainId),
  };
}
