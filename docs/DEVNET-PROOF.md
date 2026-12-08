# Solana Devnet 온체인 실행 기록

> **문서 안내:** 최신 **Solana Mainnet** 및 Devnet 통합 실행 기록은 [**GitHub Wiki — 온체인 실행 기록**](https://github.com/dinggi5/budu/wiki/Onchain-Proofs)과 [docs/MAINNET-PROOF.md](MAINNET-PROOF.md)에서 확인할 수 있습니다.

앱을 설치하지 않아도 브라우저나 `curl` 한 줄로 **부두가 실제로 실행한 Solana devnet 트랜잭션**을 확인할 수 있습니다.

---

## 1. x402 AI 에이전트 실결제 (USDC `TransferChecked` + 위임장 `Memo`)

AI 에이전트(`antigravity`)가 부산항 입항 준비 묶음 브리핑(`/busan-arrival-brief`)을 요청하고, 부두 지갑이 AI 예산(위임장) 해시를 실은 v0 트랜잭션을 직접 조립·부분 서명해 x402 페이실리테이터를 거쳐 Solana devnet에 정산한 실제 트랜잭션입니다.

| 항목 | 값 |
|---|---|
| **정산 TX** | [`5uBETEMXneBiEx5Qj29Cg8zoR7cMpVg7WAK3Lag3aApygmCrsV7dGmMWWnwxZirp6jVUKcikt21j3Z2qTSNKGdPW`](https://explorer.solana.com/tx/5uBETEMXneBiEx5Qj29Cg8zoR7cMpVg7WAK3Lag3aApygmCrsV7dGmMWWnwxZirp6jVUKcikt21j3Z2qTSNKGdPW?cluster=devnet) |
| **원클릭 웹 검증 (7항목 전체)** | [**부두 웹 검증기에서 7항목 전체 확인 →**](https://dinggi5.github.io/budu/#tx=5uBETEMXneBiEx5Qj29Cg8zoR7cMpVg7WAK3Lag3aApygmCrsV7dGmMWWnwxZirp6jVUKcikt21j3Z2qTSNKGdPW&net=devnet&p=eyJtIjp7Im1lc3NhZ2UiOiJ7XCJ2XCI6MSxcImtpbmRcIjpcImJ1ZHUubWFuZGF0ZVwiLFwiaWRcIjpcIm0tMTc5NjY3MDk2Ni1iM2I1YWNmNVwiLFwiY2hhaW5faWRcIjoxMDMsXCJmcm9tXCI6XCI3Y1BFa29pY0I0QWRzMVBxWnpKOXhVV25KWmN6VVBDNkpxTnJzTmNFQ29QMVwiLFwic2lnbmVyX3JvbGVcIjpcIndhbGxldFwiLFwiYWdlbnRcIjpcImFudGlncmF2aXR5XCIsXCJhZ2VudF9rZXlcIjpcIjRkeVFHWjRCUnRmYTdBcTZwOXRuUUNURlM2UlhISlBtZGpZSEtTTVBEOW5kXCIsXCJidWRnZXRcIjpcIjEwMDAwMDAwXCIsXCJkYWlseVwiOlwiNTAwMDAwMFwiLFwic2VsbGVyc1wiOltdLFwiZXhwaXJlc19hdFwiOjE3OTg4MzA5NjYsXCJpc3N1ZWRfYXRcIjoxNzk2NjcwOTY2LFwicHJldlwiOlwibS0xNzk2MjMwNTUzLTk5YWU3YmUwXCIsXCJyZXZva2VkXCI6ZmFsc2V9Iiwic2lnbmVyIjoiN2NQRWtvaWNCNEFkczFQcVp6Sjl4VVduSlpjelVQQzZKcU5yc05jRUNvUDEiLCJzaWciOiIzR213d3BDWWJWcDZGdHJ0TFpFdWtIY1hjOEdOZ203WlhUdDdWUThtUExwMmNINTkzVm9KTnp6cHRwSlVhOVRMVDVwTDhITnloRGRjbUF6UHhvZWlCZUNLIn0sInIiOnsibWVzc2FnZSI6IntcInZcIjoxLFwia2luZFwiOlwiYnVkdS5yZWNlaXB0XCIsXCJjaGFpbl9pZFwiOjEwMyxcInBheW1lbnRfc2lnXCI6XCIzR0FlS05Nd2t1bUVoZE1BeXNOVmpjOVBaUTMzSkxMQ1hFZTN1a3hzNTI2bTlvTFlUblJVeU1WcnlyTGdvQ29CZXBVVk5NODFxazNVWUFGZU5wMjQyVEV3XCIsXCJzZXR0bGVfdHhcIjpcIjV1QkVURU1YbmVCaUV4NVFqMjlDZzh6b1I3Y01wVmc3V0FLM0xhZzNhQXB5Z21DcnNWN2RHbU1XV253eFppcnA2alZVS2Npa3QyMWozWjJxVFNOS0dkUFdcIixcInBheV90b1wiOlwiRnUzRVcyNXFKRVFQcG1DdDk3VXFqQnVFWWRra2tmbXhxVk44UlhKeHE2ZWlcIixcImFtb3VudFwiOlwiNjAwMDBcIixcIm1ldGhvZFwiOlwiR0VUXCIsXCJ1cmxcIjpcImh0dHA6Ly8xMjcuMC4wLjE6NDAyMS9idXNhbi1hcnJpdmFsLWJyaWVmXCIsXCJyZWNlaXZlZF9hdFwiOjE3OTY2NzI0ODUsXCJzaGEyNTZcIjpcIjRkNzgxNDliZjJhZWZmZjFjZDJkNGNjMTlkYjRlZDY2YmYyY2RkY2VmMTU4ZjNiZTYyMzk4NGVkN2I5MTA1NWRcIixcImJ5dGVzXCI6MTE0MCxcImNvbnRlbnRfdHlwZVwiOlwiYXBwbGljYXRpb24vanNvblwiLFwiam9iXCI6XCJITU0g6rCA7Jio7Zi4IOu2gOyCsCDsnoXtla0g7KSA67mEXCIsXCJtYW5kYXRlXCI6XCJtLTE3OTY2NzA5NjYtYjNiNWFjZjVcIixcImFnZW50XCI6XCJhbnRpZ3Jhdml0eVwifSIsInNpZ25lciI6IjRkeVFHWjRCUnRmYTdBcTZwOXRuUUNURlM2UlhISlBtZGpZSEtTTVBEOW5kIiwic2lnIjoiMzJMVXM3YkQ3cjFKYkJUWkszRXh3R21WeDdxdTVWQUE2b0FLVHQzdkgxUjJrVVR1VGdnZUVjRms1dVJFUG1QSmtWa2VZZ0Rlbm1kVlpxSEREVmRuYzJLMSJ9LCJvIjoiZGluZ2dpNS5naXRodWIuaW8vYnVkdSIsInMiOiIzR0FlS05Nd2t1bUVoZE1BeXNOVmpjOVBaUTMzSkxMQ1hFZTN1a3hzNTI2bTlvTFlUblJVeU1WcnlyTGdvQ29CZXBVVk5NODFxazNVWUFGZU5wMjQyVEV3In0) |
| **지갑 주소 (서명자)** | `7cPEkoicB4Ads1PqZzJ9xUWnJZczUPC6JqNrsNcECoP1` (`dinggi5.github.io/budu/.well-known/budu.json` 등록) |
| **수신자 (판매자)** | `Fu3EW25qJEQPpmCt97UqjBuEYdkkkfmxqVN8RXJxq6ei` |
| **금액 / 민트** | `0.06 USDC` (`60,000` base units) · Circle devnet USDC (`4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU`) |
| **온체인 명령 구성** | `ComputeBudget` (`37,500 CU`, `1 µL/CU`) → `SPL Token TransferChecked` → `SPL Memo` (`budu:46a255f833d842d2252bb6006cd867de:192f6fdb85a4e9da09e9ad1d0e689197`) |
| **조달 영수증 SHA-256** | `4d78149bf2aefff1cd2d4cc19db4ed66bf2cddcef158f3be623984ed7b91055d` (`GET /busan-arrival-brief`, `1,140 bytes`, `antigravity` Ed25519 서명) |
| **온체인 상태** | `finalized`, `err: null`, `26,812 CU` |

### 추가 devnet 실결제 기록

| 금액 | 정산 TX (Solana Explorer) | 웹 검증기 |
|---|---|---|
| `0.01 USDC` | [`7sBRWTYe…gffs`](https://explorer.solana.com/tx/7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs?cluster=devnet) | [검증하기](https://dinggi5.github.io/budu/#tx=7sBRWTYekFK9H3gLKpbZvnE4DMko3nSwuyJs2SQXigSo6fFUwGCxjZvXcDx8o4xKiibn7NVSYnxXFbntYSpgffs&net=devnet&p=eyJvIjoiZGluZ2dpNS5naXRodWIuaW8vYnVkdSJ9) |
| `0.01 USDC` | [`a6oSTyKJ…8Cc`](https://explorer.solana.com/tx/a6oSTyKJhnH28tC7FchWqGEH95gSYWyFFbvfHtw8eWQxZeo52Nkx2eQJcSP5PCx3N59NFzPu5PJYYxzF8vVK8Cc?cluster=devnet) | [검증하기](https://dinggi5.github.io/budu/#tx=a6oSTyKJhnH28tC7FchWqGEH95gSYWyFFbvfHtw8eWQxZeo52Nkx2eQJcSP5PCx3N59NFzPu5PJYYxzF8vVK8Cc&net=devnet) |
| `0.05 USDC` | [`24iHeMPx…gMS`](https://explorer.solana.com/tx/24iHeMPxvTbSCX3tyW7dKrCkHN3qLtT1BsyAeNiFKJE3zTCTmiztG91HVRWgfKv7ypugC2RbrZLHQDKtU6JDKgMS?cluster=devnet) | [검증하기](https://dinggi5.github.io/budu/#tx=24iHeMPxvTbSCX3tyW7dKrCkHN3qLtT1BsyAeNiFKJE3zTCTmiztG91HVRWgfKv7ypugC2RbrZLHQDKtU6JDKgMS&net=devnet) |

### 터미널에서 직접 확인 (`curl`)

```bash
curl -s https://api.devnet.solana.com -X POST -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"getTransaction","params":["5uBETEMXneBiEx5Qj29Cg8zoR7cMpVg7WAK3Lag3aApygmCrsV7dGmMWWnwxZirp6jVUKcikt21j3Z2qTSNKGdPW",{"encoding":"jsonParsed","maxSupportedTransactionVersion":0}]}'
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
