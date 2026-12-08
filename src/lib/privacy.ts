// 프라이버시 모드(잔액·금액 가리기) 컨텍스트 — 홈 눈 아이콘과 설정 «보안» 토글이 같은 상태를 공유한다.
// 승인 창(PaymentApprovalModal)과 보내기 확인 창(SendSheet)은 실제 금액을 반드시 보여야 하므로 여기 묶지 않는다.

import { createContext, useContext, useEffect, useRef } from "react";

export const MASK = "••••";

export type PrivacyState = {
  hideBalances: boolean;
  toggleHideBalances: () => void;
};

export const PrivacyCtx = createContext<PrivacyState>({
  hideBalances: false,
  toggleHideBalances: () => {},
});

export function usePrivacy(): PrivacyState {
  return useContext(PrivacyCtx);
}

/** 창 숨김(닫기 버튼 · ⌘W 등 `document.hidden`) 시 입력 중인 비밀번호·복구 문구·비밀키를 즉시 비운다. */
export function useClearOnHidden(clear: () => void): void {
  const ref = useRef(clear);
  ref.current = clear;
  useEffect(() => {
    const onVis = () => {
      if (document.hidden) ref.current();
    };
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);
}
