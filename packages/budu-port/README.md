# budu-port

부산항 데이터(`/wave`, `/tide`, `/congestion`, `/busan-arrival-brief`)를 AI 에이전트에게 **x402(솔라나 USDC)**로 건당 판매하는 서버입니다.

## 환경변수

| 변수 | 기본값 | 설명 |
|---|---|---|
| `NETWORK` | `devnet` | `devnet` 또는 `mainnet` (`solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp`) |
| `PAY_TO` | (데브넷만 `.seller-devnet.json`) | USDC 를 받을 솔라나 주소 (**메인넷에서는 필수**) |
| `FACILITATOR_URL` | 데브넷 `https://x402.org/facilitator`<br>메인넷 `https://facilitator.payai.network` | x402 검증·정산 페이실리테이터 URL |
| `FACILITATOR_API_KEY` | 없음 | 페이실리테이터 인증 API 키(`Authorization: Bearer <키>`로 `verify`/`settle`/`supported`에 첨부) |
| `FACILITATOR_AUTH_HEADER` | 없음 | `Authorization` 헤더 원문을 직접 지정할 때 사용(`FACILITATOR_API_KEY`보다 우선) |
| `KMA_AUTH_KEY` | 없음(샘플) | 기상청 API허브 인증키 (`/wave`) |
| `DATA_GO_KR_KEY` | 없음(샘플) | 공공데이터포털 인증키 (`/tide`, `/congestion`) |
| `HOST` | `0.0.0.0` | 바인딩 주소 |
| `PORT` | `4021` | 리슨 포트 |

### 메인넷 운영 체크리스트
- **페이실리테이터(PayAI)**: 기본값 `https://facilitator.payai.network` 는 `x402` v2 `exact` 스킴과 구매자 SOL 가스비 대납(feePayer)을 지원합니다. 초기 무료 크레딧 소진 후에는 PayAI API 키를 발급받아 `FACILITATOR_API_KEY`로 설정하세요.
- **수취 주소(`PAY_TO`)의 USDC 토큰 계정(ATA)**: 새 지갑 주소에 메인넷 USDC ATA가 없으면 구매자 지갑이 결제 전에 중단합니다. 배포 전에 `PAY_TO` 주소로 소액(예: 0.01 USDC)을 한 번 받아 USDC 계정을 열어 두세요.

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
