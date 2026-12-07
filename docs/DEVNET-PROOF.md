# Solana Devnet 온체인 실행 기록

앱을 설치하지 않아도 브라우저나 `curl` 한 줄로 **부두가 실제로 실행한 Solana devnet 트랜잭션**을 확인할 수 있습니다.

---

## 1. x402 AI 에이전트 실결제 (USDC `TransferChecked` + `Memo`)

AI 에이전트(`claude-code`)가 부산항 파고 데이터(`/wave`)를 요청하고, 부두 지갑이 v0 트랜잭션을 직접 조립·부분 서명해 x402 페이실리테이터를 거쳐 Solana devnet에 정산한 실제 트랜잭션입니다.

| 항목 | 값 |
|---|---|
| **정산 TX** | [`7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs`](https://explorer.solana.com/tx/7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs?cluster=devnet) |
| **원클릭 웹 검증** | [**부두 웹 검증기에서 바로 확인 →**](https://dinggi5.github.io/budu/#tx=7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs&net=devnet&p=eyJvIjoiZGluZ2dpNS5naXRodWIuaW8vYnVkdSJ9) |
| **지갑 주소 (서명자)** | `7cPEkoicB4Ads1PqZzJ9xUWnJZczUPC6JqNrsNcECoP1` |
| **수신자 (판매자)** | `Fu3EW25qJEQPpmCt97UqjBuEYdkkkfmxqVN8RXJxq6ei` |
| **금액 / 민트** | `0.01 USDC` (`10,000` base units) · Circle devnet USDC (`4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU`) |
| **온체인 명령 구성** | `ComputeBudget` (unit limit + price) → `SPL Token TransferChecked` → `SPL Memo` (`bd19a9a4bf2d31d533e98df15a339c98`) |
| **조달 영수증 SHA-256** | `2c18c4eb525fb1babc01cdf37f9171d8bb8e5a553bae649719ceae2859482fe9` (`GET /wave`, `316 bytes`, `claude-code` Ed25519 서명) |
| **온체인 상태** | `finalized`, `err: null` |

### 추가 devnet 실결제 기록

| 금액 | 정산 TX (Solana Explorer) | 웹 검증기 |
|---|---|---|
| `0.01 USDC` | [`a6oSTyKJ…8Cc`](https://explorer.solana.com/tx/a6oSTyKJhnH28tC7FchWqGEH95gSYWyFFbvfHtw8eWQxZeo52Nkx2eQJcSP5PCx3N59NFzPu5PJYYxzF8vVK8Cc?cluster=devnet) | [검증하기](https://dinggi5.github.io/budu/#tx=a6oSTyKJhnH28tC7FchWqGEH95gSYWyFFbvfHtw8eWQxZeo52Nkx2eQJcSP5PCx3N59NFzPu5PJYYxzF8vVK8Cc&net=devnet) |
| `0.05 USDC` | [`24iHeMPx…gMS`](https://explorer.solana.com/tx/24iHeMPxvTbSCX3tyW7dKrCkHN3qLtT1BsyAeNiFKJE3zTCTmiztG91HVRWgfKv7ypugC2RbrZLHQDKtU6JDKgMS?cluster=devnet) | [검증하기](https://dinggi5.github.io/budu/#tx=24iHeMPxvTbSCX3tyW7dKrCkHN3qLtT1BsyAeNiFKJE3zTCTmiztG91HVRWgfKv7ypugC2RbrZLHQDKtU6JDKgMS&net=devnet) |

### 터미널에서 직접 확인 (`curl`)

```bash
curl -s https://api.devnet.solana.com -X POST -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"getTransaction","params":["7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs",{"encoding":"jsonParsed","maxSupportedTransactionVersion":0}]}'
```

---

## 2. Squads v4 비즈니스 금고 & 온체인 `SpendingLimit` 등록

부두 v1.4.0은 회사 본체 자금을 **Squads v4 온체인 Vault PDA**에 보관하고, 부두 지갑을 `SpendingLimit` 서명자로 등록해 정해진 주기·상한 안에서만 충전하는 구조를 채택했습니다.  
(메인넷 기본 x402 페이실리테이터가 최상위 `TransferChecked`만 허용하고 CPI 기반 스마트월렛 결제를 열지 않기 때문에, **온체인 금고 상한 → 부두 운영 지갑 충전 → x402 표준 결제**로 호환성과 온체인 통제를 동시에 확보했습니다.)

| 항목 | 값 |
|---|---|
| **생성 · 한도 등록 TX** | [`2AeZpThyMu74ryLdB8c2ydEkbHyUvDSnKm1BSEw7gsw7FjqyVqN69CZa13a8SXg9uhta7xWC8nsbfcz3p57PRop`](https://explorer.solana.com/tx/2AeZpThyMu74ryLdB8c2ydEkbHyUvDSnKm1BSEw7gsw7FjqyVqN69CZa13a8SXg9uhta7xWC8nsbfcz3p57PRop?cluster=devnet) |
| **Squads v4 프로그램** | `SQDS4ep65T869zMMBKyuUq6aD6EgTu8psMjkvj52pCf` |
| **Multisig PDA** | [`GaPH3eSthHPPdZ55btQdq9nWHirM2Q54oXGnhWVQqwuX`](https://explorer.solana.com/address/GaPH3eSthHPPdZ55btQdq9nWHirM2Q54oXGnhWVQqwuX?cluster=devnet) |
| **SpendingLimit PDA** | [`EJVckJ7KQbwbWmVfB1xjUCQ1qvkESbf324SYHE3wFrUq`](https://explorer.solana.com/address/EJVckJ7KQbwbWmVfB1xjUCQ1qvkESbf324SYHE3wFrUq?cluster=devnet) |
| **Vault PDA (입금 주소)** | [`BYkkY28iBHgR1uPkEexWaytn9y8o2uq3CrW1ecz2gaN4`](https://explorer.solana.com/address/BYkkY28iBHgR1uPkEexWaytn9y8o2uq3CrW1ecz2gaN4?cluster=devnet) |
| **온체인 실행 로그** | `MultisigCreateV2` → `MultisigAddSpendingLimit` → Vault USDC ATA `CreateIdempotent` (`err: null`, `finalized`) |

### 터미널에서 직접 확인 (`curl`)

```bash
curl -s https://api.devnet.solana.com -X POST -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"getTransaction","params":["2AeZpThyMu74ryLdB8c2ydEkbHyUvDSnKm1BSEw7gsw7FjqyVqN69CZa13a8SXg9uhta7xWC8nsbfcz3p57PRop",{"encoding":"jsonParsed","maxSupportedTransactionVersion":0}]}'
```
