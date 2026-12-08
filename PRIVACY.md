# 개인정보 처리방침

부두는 별도 운영 서버를 두지 않는 로컬 지갑 앱입니다.

## 수집하지 않는 것

- 회원가입, 로그인, 기기 식별자, 오류 추적 도구, 사용 분석 도구가 없습니다.
- 지갑 키, 복구 단어, 비밀번호, 회사 신원 정보, 한도 설정, 결제 내역은 모두 사용자의 기기(`~/.budu`) 안에만 저장되며, 외부 서버에 전송되지 않습니다.

## 외부로 나가는 정보

앱의 기본 작동을 위해 아래 외부 서비스와 직접 통신합니다.

| 대상 | 전송되는 정보 | 목적 |
| :--- | :--- | :--- |
| 솔라나 RPC 서버 (설정에서 커스텀 가능) | 지갑 주소, 서명된 거래 | 잔액 조회, 결제 전송 |
| 판매자 서버 (AI 에이전트가 호출하는 곳) | API 요청 내용, 결제 증명(x402) | 데이터 구매 및 정산 |
| 솔라나 블록체인 | 송수신 주소, 금액, 시각 | 거래 기록 |
| 시세 서버 (CoinGecko) | USDC·SOL 시세를 묻는 고정된 요청(메인넷에서 표시 통화가 켜져 있고 앱 화면이 떠 있는 동안 5분마다). 지갑 주소와 잔액은 보내지 않으며, 설정에서 끄면 요청하지 않습니다 | 잔액의 원화·달러 어림값 표시 |
| GitHub Releases (`latest.json`) | 최신 버전 메타데이터 조회(앱 시작 시 자동 확인이 켜져 있거나 사용자가 «업데이트 확인»을 누를 때). 버전 확인 외 개인·지갑 정보는 전송하지 않으며, 설정에서 자동 확인을 끌 수 있습니다 | 앱 내 서명된 업데이트 확인 및 설치 |

외부 서비스로 전달된 정보는 각 서비스의 정책을 따릅니다.

## 블록체인 기록과 복구 단어

- 블록체인에 기록된 거래 내역은 누구나 열람할 수 있으며, 기록된 뒤에는 수정하거나 지울 수 없습니다.
- 복구 단어와 비밀번호는 사용자 보관이 원칙입니다. 분실 시 개발자를 포함한 누구도 지갑을 되찾아 줄 수 없고, 책임질 수 없습니다.

## 문의

개인정보 처리방침에 대한 문의는 [GitHub Issues](https://github.com/dinggi5/budu/issues)로 남겨 주세요.

---

## Privacy Policy (English Summary)

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

Budu is a local, non-custodial desktop wallet application with no backend server operated by the developers.

- **No Data Collection:** Budu has no user registration, login, device identifiers, analytics, telemetry, or crash reporting. Wallet keys, recovery phrases, passwords, business identity details, spending limits, and payment logs are stored exclusively on the user's local device (`~/.budu`) and are never transmitted to any developer server.
- **User-Initiated External Connections:**
  - **Solana RPC server (user-configurable):** Public address and signed transactions for balance lookup and settlement.
  - **x402 Seller servers (invoked by the user's connected AI agent):** API requests and x402 payment proofs for data purchase and settlement.
  - **Solana blockchain:** Public sender/recipient addresses, amounts, and timestamps recorded on-chain.
  - **CoinGecko API (optional, mainnet only):** Fixed USDC/SOL exchange rate request every 5 minutes while the app window is open and Display Currency is enabled. No wallet address or balance is sent; disabling Display Currency in Settings stops all requests.
  - **GitHub Releases (`latest.json`, optional):** Reads public release metadata (`latest.json`) when automatic startup update checks are enabled or when the user clicks «Check now» in Settings. No personal or wallet data is transmitted; startup checks can be disabled in Settings.
- **On-Chain Records & Recovery:** Blockchain transactions are public and immutable. Users are solely responsible for safeguarding their recovery phrase and password.
- **Contact:** Please open an issue at [GitHub Issues](https://github.com/dinggi5/budu/issues).

---

*최종 수정: 2026-12-08*
