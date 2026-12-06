// 설정 보호의 두 창 — 평소엔 아무것도 안 보인다.
//   SealAlert    앱 밖에서 설정이 느슨해졌을 때(큰 창만). [되돌리기] / [바뀐 값 사용](비밀번호).
//                보호 기록이 지워졌으면 되돌릴 값이 없다 — 알리고 지금 값을 보여 준 뒤 [닫기] 하나. 닫으면 지금 값을 새 기준으로
//                서명한다(잠겨 있으면 비밀번호 창부터 — `seal_adopt` + `withUnlock`).
//   UnlockPrompt 잠긴 채 보호 대상 설정을 바꾸려 할 때 — 비밀번호로 세션을 풀고 그 일을 다시 한다(`lib/sealUnlock`).

export { SealAlert, type SealCheck } from "./seal/SealAlert";
export { UnlockPrompt } from "./seal/UnlockPrompt";
