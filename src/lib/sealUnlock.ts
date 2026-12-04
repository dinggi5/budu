// 설정 보호 — 잠긴 채 자율 결제를 넓히는 변경(한도·자율 금액 올림, 주소·AI 추가)은 백엔드가 `SEAL_NEEDS_UNLOCK` 으로 돌려보낸다.
// `withUnlock` 이 그걸 받으면 비밀번호 창(`UnlockPrompt`)을 띄워 세션을 풀고 같은 일을 한 번 더 한다. 취소하면 아무것도 안 바뀐다.

import { t } from "@/lib/i18n";

export const SEAL_NEEDS_UNLOCK = "SEAL_NEEDS_UNLOCK";

type Asker = () => Promise<boolean>;
let asker: Asker | null = null;

/** `UnlockPrompt` 가 마운트될 때 자기를 건다. */
export function setUnlockAsker(a: Asker | null) {
  asker = a;
}

export async function withUnlock<T>(fn: () => Promise<T>): Promise<T> {
  try {
    return await fn();
  } catch (e) {
    // 연결 대행 명령은 문자열이 아니라 `{ message }` 객체로 실패한다.
    const msg = typeof e === "object" && e !== null && "message" in e ? String((e as { message: unknown }).message) : String(e);
    if (!msg.includes(SEAL_NEEDS_UNLOCK) || !asker) throw e;
    const ok = await asker();
    if (!ok) throw t("저장하지 않았습니다.", "Nothing was saved.");
    return await fn();
  }
}
