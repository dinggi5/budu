# Solana Mainnet 온체인 실행 기록

> **문서 안내:** Mainnet · Devnet 통합 실행 기록은 [**GitHub Wiki — 온체인 실행 기록**](https://github.com/dinggi5/budu/wiki/Onchain-Proofs)에서도 보실 수 있습니다.

앱을 설치하지 않아도 브라우저나 `curl` 한 줄로 **부두가 실제로 실행한 Solana mainnet-beta 트랜잭션**을 확인할 수 있습니다.  
(devnet 실결제 및 Squads v4 금고 생성 기록은 [docs/DEVNET-PROOF.md](DEVNET-PROOF.md)에 남아 있습니다.)

---

## 1. x402 AI 에이전트 실결제 (USDC `TransferChecked` + 위임장 `Memo`)

AI 에이전트(`antigravity`)가 부산항 입항 준비 묶음 브리핑(`/busan-arrival-brief`)을 요청하고, 부두 지갑이 AI 예산(위임장) 해시를 실은 v0 트랜잭션을 직접 조립·부분 서명해 PayAI x402 페이실리테이터(`https://facilitator.payai.network`, SOL 수수료 대납 · 구매자 0 SOL)를 거쳐 Solana mainnet-beta에 정산한 실제 트랜잭션입니다.

| 항목 | 값 |
|---|---|
| **정산 TX** | [`3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu`](https://explorer.solana.com/tx/3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu) |
| **원클릭 웹 검증 (7항목 전체)** | [**부두 웹 검증기에서 7항목 전체 확인 →**](https://dinggi5.github.io/budu/#tx=3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu&net=mainnet&p=eyJtIjp7Im1lc3NhZ2UiOiJ7XCJ2XCI6MSxcImtpbmRcIjpcImJ1ZHUubWFuZGF0ZVwiLFwiaWRcIjpcIm0tMTc5NjcxMTY0NS1lOWZjYjE3NFwiLFwiY2hhaW5faWRcIjoxMDEsXCJmcm9tXCI6XCI3Y1BFa29pY0I0QWRzMVBxWnpKOXhVV25KWmN6VVBDNkpxTnJzTmNFQ29QMVwiLFwic2lnbmVyX3JvbGVcIjpcIndhbGxldFwiLFwiYWdlbnRcIjpcImFudGlncmF2aXR5XCIsXCJhZ2VudF9rZXlcIjpcIjRkeVFHWjRCUnRmYTdBcTZwOXRuUUNURlM2UlhISlBtZGpZSEtTTVBEOW5kXCIsXCJidWRnZXRcIjpcIjUwMDAwMDBcIixcImRhaWx5XCI6XCI1MDAwMDAwXCIsXCJzZWxsZXJzXCI6W10sXCJleHBpcmVzX2F0XCI6MTc5OTMwMzY0NSxcImlzc3VlZF9hdFwiOjE3OTY3MTE2NDUsXCJwcmV2XCI6XCJcIixcInJldm9rZWRcIjpmYWxzZX0iLCJzaWduZXIiOiI3Y1BFa29pY0I0QWRzMVBxWnpKOXhVV25KWmN6VVBDNkpxTnJzTmNFQ29QMSIsInNpZyI6Ikd3RThoRzFETGNkQWp5ZUdhTVBOMnZaVWlHMkJoQmtqMXgzNUNYdkpiV1pEVXQ1TnQ5bU0zcGFhZmdmcHNiRjNIMjR3dmp1cDlxQ05VMzVpY3JQRDg1MSJ9LCJyIjp7Im1lc3NhZ2UiOiJ7XCJ2XCI6MSxcImtpbmRcIjpcImJ1ZHUucmVjZWlwdFwiLFwiY2hhaW5faWRcIjoxMDEsXCJwYXltZW50X3NpZ1wiOlwiNjNzOVpwQXB0M1NlQlJINGFLY3lxekFQbmROZ2pNZExHMmk4Zk5mZzkxaTNhZFY5dmd5YjVmUGZqcE04RGlrUHhmR2I1SGRZVVREampzdzd4V3VUdDJ2Q1wiLFwic2V0dGxlX3R4XCI6XCIzZWhzdU1rWjhqMzFIYkNxUUdzb25YcGJOaFhVYmZYVkRuZ2dmN1o2cXdNVHd6S1o0Qm0zQWlpSDRZdnlUY0s3NFNrS1Y0VE4zcUZTYko2WTNkUHdCWkh1XCIsXCJwYXlfdG9cIjpcIkZUSnYyMTZtM1R4Z1NwVkpLNXNyN0pmb1hDdVVCOFdzbm15YjREN0JjaXd3XCIsXCJhbW91bnRcIjpcIjYwMDAwXCIsXCJtZXRob2RcIjpcIkdFVFwiLFwidXJsXCI6XCJodHRwOi8vMTI3LjAuMC4xOjQwMjEvYnVzYW4tYXJyaXZhbC1icmllZlwiLFwicmVjZWl2ZWRfYXRcIjoxNzk2NzE1ODI0LFwic2hhMjU2XCI6XCJjNWM0NzRhZjQ2YWI3MWRiNzI0M2FlMWZiNTNlYmM4YjZlOWRmZWVhYmE0MDY4YWIzZmRlZDNmMmRmNjQzOWMxXCIsXCJieXRlc1wiOjExNDAsXCJjb250ZW50X3R5cGVcIjpcImFwcGxpY2F0aW9uL2pzb25cIixcImpvYlwiOlwiSE1NIOqwgOyYqO2YuCDrtoDsgrDtla0g7J6F7ZWtIOykgOu5hFwiLFwibWFuZGF0ZVwiOlwibS0xNzk2NzExNjQ1LWU5ZmNiMTc0XCIsXCJhZ2VudFwiOlwiYW50aWdyYXZpdHlcIn0iLCJzaWduZXIiOiI0ZHlRR1o0QlJ0ZmE3QXE2cDl0blFDVEZTNlJYSEpQbWRqWUhLU01QRDluZCIsInNpZyI6IjVteXNDUGlpYWdXMktaNDE1djhUc2haa1M1RER6SFV1N3J6Vlc5WmV1SjZGRmJpUEJ5QWVxQ0xZb04zM3lWZk5ZMkVNM2ZxcWJTQVdYTjFIZVlKQlFDQmYifSwibyI6ImRpbmdnaTUuZ2l0aHViLmlvL2J1ZHUiLCJzIjoiNjNzOVpwQXB0M1NlQlJINGFLY3lxekFQbmROZ2pNZExHMmk4Zk5mZzkxaTNhZFY5dmd5YjVmUGZqcE04RGlrUHhmR2I1SGRZVVREampzdzd4V3VUdDJ2QyJ9) |
| **지갑 주소 (서명자)** | `7cPEkoicB4Ads1PqZzJ9xUWnJZczUPC6JqNrsNcECoP1` (`dinggi5.github.io/budu/.well-known/budu.json` 등록) |
| **수신자 (판매자)** | `FTJv216m3TxgSpVJK5sr7JfoXCuUB8Wsnmyb4D7Bciww` |
| **금액 / 민트** | `0.06 USDC` (`60,000` base units) · Circle mainnet USDC (`EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v`) |
| **온체인 명령 구성** | `ComputeBudget` (`37,500 CU`, `1 µL/CU`) → `SPL Token TransferChecked` → `SPL Memo` (`budu:32cb3ee7352b92c4eff5e8d957f58717:f56452b29998a3b5c7b752affeebb76b`) |
| **조달 영수증 SHA-256** | `c5c474af46ab71db7243ae1fb53ebc8b6e9dfeeaba4068ab3fded3f2df6439c1` (`GET /busan-arrival-brief`, `1,140 bytes`, `antigravity` Ed25519 서명) |
| **온체인 상태** | `finalized`, `err: null`, `26,812 CU`, `slot 478911760` |

### 터미널에서 직접 확인 (`curl`)

```bash
curl -s https://api.mainnet-beta.solana.com -X POST -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"getTransaction","params":["3ehsuMkZ8j31HbCqQGsonXpbNhXUbfXVDnggf7Z6qwMTwzKZ4Bm3AiiH4YvyTcK74SkKV4TN3qFSbJ6Y3dPwBZHu",{"encoding":"jsonParsed","maxSupportedTransactionVersion":0}]}'
```

---

## 2. Squads v4 비즈니스 금고 · 온체인 `SpendingLimit` · 부두 앱 실충전

회사 본체 자금을 외부 관리자 지갑(`9N2gLkr…YFt`, 1 of 1 멀티시그)이 통제하는 **Squads v4 온체인 Vault PDA**에 분리 보관하고, 부두 지갑(`7cPEkoi…oP1`)에는 멀티시그 권한 없이 **`0.5 USDC / Day` 온체인 `SpendingLimit`만 부여**한 뒤, 부두 앱(Mainnet)에서 직접 서명·시뮬레이션·충전(`SpendingLimitUse`)을 실행한 실제 Solana mainnet-beta 기록입니다.

| 항목 | 값 |
| :--- | :--- |
| **부두 앱 실충전 TX (`SpendingLimitUse`)** | [`4gpUn2avAM2npiy4rNQRumuj45dnsY9DUdQjsTWdPjjEbMtcLHg7NU3XgaAie4SiqdffPE6xnH9XQAf2sh4ZdDbf`](https://explorer.solana.com/tx/4gpUn2avAM2npiy4rNQRumuj45dnsY9DUdQjsTWdPjjEbMtcLHg7NU3XgaAie4SiqdffPE6xnH9XQAf2sh4ZdDbf) (`0.1 USDC` 충전 · `0.5 → 0.4` / `1.94 → 2.04` · `69,175 CU` · `slot 479000239` · `finalized`) |
| **금고 생성 TX (`MultisigCreateV2`)** | [`3BKVFeZ5mF6HNXEyKnPaozi64A9Ncsem4nVWgptDK3gDJDBx6o4gzdi1kim7LD1DZXJzcL7z4UyhSX6NPPtdyung`](https://explorer.solana.com/tx/3BKVFeZ5mF6HNXEyKnPaozi64A9Ncsem4nVWgptDK3gDJDBx6o4gzdi1kim7LD1DZXJzcL7z4UyhSX6NPPtdyung) (`slot 478995998` · `finalized`) |
| **한도 등록 TX (`AddSpendingLimit`)** | [`LD2ztXAtFkz6LSQcfD12dgjdjVa4JQRgKPdeTSM43W4qFzuxbWPE7D4Qu4DfPfHEkA7XRoWAkAYcCYGuRUNSVEL`](https://explorer.solana.com/tx/LD2ztXAtFkz6LSQcfD12dgjdjVa4JQRgKPdeTSM43W4qFzuxbWPE7D4Qu4DfPfHEkA7XRoWAkAYcCYGuRUNSVEL) (`0.5 USDC / Day` · `finalized`) |
| **Squads v4 프로그램** | `SQDS4ep65T869zMMBKyuUq6aD6EgTu8psMjkvj52pCf` |
| **Multisig PDA** | [`FpsmqbghEtSAy6dmm3XsWVgrBDgYGnXL7L6kQh9VaHTn`](https://explorer.solana.com/address/FpsmqbghEtSAy6dmm3XsWVgrBDgYGnXL7L6kQh9VaHTn) (관리자: `9N2gLkr2U7QMh5NVgxkjkNeHUmNzu49Anvnx4FEtkYFt`) |
| **Vault PDA (입금 주소)** | [`ABMXiL9YVVg6k9HN29Qdin9qba9YpTfU66zfExeuoqSB`](https://explorer.solana.com/address/ABMXiL9YVVg6k9HN29Qdin9qba9YpTfU66zfExeuoqSB) |
| **SpendingLimit PDA** | [`APqu4VAUTSwc8osQieHJfT8K7A7ifaXWkvgSidkbTV3z`](https://explorer.solana.com/address/APqu4VAUTSwc8osQieHJfT8K7A7ifaXWkvgSidkbTV3z) (Member & Destination: `7cPEkoicB4Ads1PqZzJ9xUWnJZczUPC6JqNrsNcECoP1`) |

### 터미널에서 직접 확인 (`curl`)

```bash
curl -s https://api.mainnet-beta.solana.com -X POST -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"getTransaction","params":["4gpUn2avAM2npiy4rNQRumuj45dnsY9DUdQjsTWdPjjEbMtcLHg7NU3XgaAie4SiqdffPE6xnH9XQAf2sh4ZdDbf",{"encoding":"jsonParsed","maxSupportedTransactionVersion":0}]}'
```
