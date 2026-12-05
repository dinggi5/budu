# budu-port

부산항 데이터(`/wave`, `/tide`, `/congestion`, `/busan-arrival-brief`)를 AI 에이전트에게 **x402(솔라나 USDC)**로 건당 판매하는 서버입니다.

## 환경변수

| 변수 | 기본값 | 설명 |
|---|---|---|
| `NETWORK` | `devnet` | `devnet` 또는 `mainnet` (`solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp`) |
| `PAY_TO` | (데브넷만 `.seller-devnet.json`) | USDC 를 받을 솔라나 주소 (**메인넷에서는 필수**) |
| `FACILITATOR_URL` | 데브넷 `https://x402.org/facilitator`<br>메인넷 `https://facilitator.payai.network` | x402 검증·정산 페이실리테이터 URL |
| `KMA_AUTH_KEY` | 없음(샘플) | 기상청 API허브 인증키 (`/wave`) |
| `DATA_GO_KR_KEY` | 없음(샘플) | 공공데이터포털 인증키 (`/tide`, `/congestion`) |
| `HOST` | `0.0.0.0` | 바인딩 주소 |
| `PORT` | `4021` | 리슨 포트 |

### 메인넷 페이실리테이터(PayAI) 조건
- 기본값으로 `https://facilitator.payai.network` 를 사용합니다(`x402` v2 `exact` 스킴, 솔라나 메인넷·데브넷 모두 지원).
- 구매자 가스비(SOL)를 페이실리테이터가 대납(feePayer)하며, 초기 무료 크레딧 이후 건당 소액 크레딧 과금 모델입니다(매출 비율 수수료 없음).
- 다른 페이실리테이터(Coinbase CDP, 자체 운영 등)를 쓰려면 `FACILITATOR_URL` 만 바꾸면 됩니다.

## 로컬 실행

```bash
# 데브넷
npm ci
npm run setup-seller
KMA_AUTH_KEY=... DATA_GO_KR_KEY=... npm start

# 메인넷
NETWORK=mainnet \
PAY_TO=<실제_솔라나_지갑_주소> \
KMA_AUTH_KEY=... \
DATA_GO_KR_KEY=... \
npm start
```

## 인터넷 배포 (Docker · Render · Fly.io · Railway)

이 폴더의 `Dockerfile` 로 바로 컨테이너를 띄울 수 있습니다.

```bash
docker build -t budu-port ./packages/budu-port
docker run -p 4021:4021 \
  -e NETWORK=mainnet \
  -e PAY_TO=<실제_솔라나_지갑_주소> \
  -e KMA_AUTH_KEY=... \
  -e DATA_GO_KR_KEY=... \
  budu-port
```

- 헬스체크 경로: `GET /health` (무료, `200 { ok: true, network, mode, uptime_secs }`)
- 무료 카탈로그: `GET /` · 판매 통계: `GET /stats`
