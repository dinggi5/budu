# 부두 (Budu)

'부두'는 부산항 업무를 하는 AI 에이전트 전용 솔라나 블록체인 지갑입니다. 에이전트가 부산항 데이터를 '부두'의 x402를 통해 USDC를 지불하여 API 등 무역에 필요한 데이터를 호출할 수 있습니다.

## 설치 (macOS, Apple Silicon)

1. [Releases](https://github.com/dinggi5/budu/releases/latest) 에서 `Budu-<버전>.dmg` 를 받습니다.
2. DMG 를 열고 `Budu.app` 을 **응용 프로그램** 폴더로 끌어 넣습니다. (AI 연결은 응용 프로그램 폴더에서 실행해야 등록됩니다.)
3. 1.0.3 부터 애플 공증본이라 경고 없이 열립니다. (1.0.2 이하는 공증 전 빌드 — 막히면 **시스템 설정 → 개인정보 보호 및 보안** 의 «그래도 열기».)
4. 지갑을 만들고 시드 12단어를 종이에 적은 뒤, 왼쪽의 «AI 연결» 에서 Claude Code 나 Codex 를 연결합니다. AI 마다 따로 키를 주고, AI 예산(예산·하루 한도·판매자·기간)을 정할 수 있습니다 — AI 예산 밖의 결제는 창 없이 막고 알려 줍니다.
   1.0.x 에서 연결해 둔 AI 는 1.1 에서 **다시 등록**해야 키가 붙습니다(그 전까지는 결제마다 승인 창).

### 데브넷에서 해 보기 (돈 안 듦)

처음 설치하면 **솔라나 메인넷**(실제 USDC)으로 시작합니다. 돈 없이 먼저 해 보려면 설정 → 네트워크에서 **데브넷**을 고르고 저장하세요 — 시험용 토큰이라 실제 돈이 들지 않습니다. 홈의 «받기» 로 주소를 복사해 아래에서 받습니다.

- 데브넷 USDC: [faucet.circle.com](https://faucet.circle.com) → *Solana Devnet* 을 고르고 주소를 붙여 넣기. 결제는 USDC 만 씁니다(SOL 필요 없음).
- 데브넷 SOL(선택, «보내기» 를 해 볼 때만 — USDC 를 보내도 수수료는 SOL 로 냅니다): [faucet.solana.com](https://faucet.solana.com).

## 개발

- 데모 판매자: `budu-port/` 의 `npm run setup-seller` → `npm start` (데브넷 USDC).
- 검사: `npm run check` (tsc · clippy `-D warnings` · cargo test · budu-port).
- 전체 구조: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- 부산 무역·블록체인 생태계 조사: [docs/RESEARCH-busan-trade.md](docs/RESEARCH-busan-trade.md)

## 라이선스

[MIT](LICENSE)
