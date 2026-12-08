# budu-port

부산항 데이터(`/wave`, `/tide`, `/congestion`, `/busan-arrival-brief`)를 AI 에이전트에게 **x402(솔라나 USDC)**로 건당 판매하는 서버입니다.

## 환경변수

| 변수 | 기본값 | 설명 |
|---|---|---|
| `NETWORK` | `devnet` | `devnet` 또는 `mainnet` (`solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp`) |
| `PAY_TO` | (데브넷만 `.seller-devnet.json`) | USDC 를 받을 솔라나 주소 (**메인넷에서는 필수**) |
| `FACILITATOR_URL` | 데브넷 `https://x402.org/facilitator`<br>메인넷 `https://facilitator.payai.network` | x402 검증·정산 페이실리테이터 HTTPS URL |
| `PAYAI_API_KEY_ID` | 없음 | PayAI 머천트 API 키 ID (`PAYAI_API_KEY_SECRET` 과 함께 설정 시 120초 Ed25519 JWT 자동 발급·갱신) |
| `PAYAI_API_KEY_SECRET` | 없음 | PayAI Ed25519 비밀키(PKCS#8 DER base64, 선택적 `payai_sk_` 접두 지원) |
| `FACILITATOR_API_KEY` | 없음 | 고정 Bearer 인증을 쓰는 **비-PayAI** 페이실리테이터용 API 키 |
| `FACILITATOR_AUTH_HEADER` | 없음 | **비-PayAI** 페이실리테이터용 `Authorization` 헤더 원문(`FACILITATOR_API_KEY`보다 우선) |
| `PUBLIC_URL` | 없음 | 리버스 프록시 뒤에서 결제 요청서(`resource`)에 실을 공개 HTTPS 오리진(예: `https://port.example.com`) |
| `TRUST_PROXY` | 없음 | Express `trust proxy` 설정(예: `1` 또는 `loopback`) |
| `KMA_AUTH_KEY` | 없음(샘플) | 기상청 API허브 인증키 (`/wave`) |
| `DATA_GO_KR_KEY` | 없음(샘플) | 공공데이터포털 인증키 (`/tide`, `/congestion`) |
| `HOST` | `0.0.0.0` | 바인딩 주소 |
| `PORT` | `4021` | 리슨 포트 (`0`~`65535`) |
| `SUPPLIERS_FILE` | 없음 | 입점 민간 공급사 레지스트리 JSON 파일 경로 (등록 무료 · 기본 수수료 10% · 도메인 인증 시 첫 100 USDC/90일 0%) |
| `LEDGER_FILE` | 없음(메모리) | 성사 거래 수수료 및 공급사 정산 내역 영속 원장 JSON 파일 경로 (**외부 공급사 등록 시 필수**, 단일 프로세스 `.lock` 보호) |
| `ALLOW_MEMORY_LEDGER` | 없음 | `1` 설정 시 외부 공급사 테스트·데모에서 영속 원장 없이 메모리 모드를 명시 허용 |
| `ADMIN_API_TOKEN` | 없음(비활성) | `/settlements`, `/settlements/payout`, `/settlements/flush` 관리자 API Bearer 토큰 (미설정 시 403 차단) |
| `GATEWAY_SIGNER_FILE` | 없음 | 온체인 USDC 일괄 정산(`POST /settlements/payout` 또는 오프라인 CLI `--execute`) 시 사용할 게이트웨이 서명 키 JSON 경로 (`PAY_TO` 일치 검증) |
| `ORG_DOMAIN` | 없음 | `/directory` 에 표시할 게이트웨이 운영 도메인(검증 완료 시에만 `domain_verified: true`) |

### 메인넷 운영 체크리스트
- **페이실리테이터(PayAI)**: 기본값 `https://facilitator.payai.network` 는 `x402` v2 `exact` 스킴과 구매자 SOL 가스비 대납(feePayer)을 지원합니다. 초기 무료 크레딧 소진 후에는 PayAI 대시보드에서 키를 발급받아 `PAYAI_API_KEY_ID` 와 `PAYAI_API_KEY_SECRET` 을 설정하세요(단기 Ed25519 JWT 로 자동 서명되며, 비밀키 원문을 Bearer 로 전송하지 않습니다).
- **수취 주소(`PAY_TO`)의 USDC 토큰 계정(ATA)**: 새 지갑 주소에 메인넷 USDC ATA가 없으면 구매자 지갑이 결제 전에 중단합니다. 배포 전에 `PAY_TO` 주소로 소액(예: 0.01 USDC)을 한 번 받아 USDC 계정을 열어 두세요.
- **프록시 뒤 배포**: HTTPS 를 프록시에서 종료하는 환경에서는 `PUBLIC_URL=https://<도메인>`(또는 `TRUST_PROXY`)을 설정해 402 요청서에 정확한 공개 URL 이 실리게 하세요.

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
  -e PUBLIC_URL=https://port.example.com \
  -e KMA_AUTH_KEY=... \
  -e DATA_GO_KR_KEY=... \
  budu-port
```

- 생존 확인: `GET /health` (무료, `200 { ok: true, network, mode, uptime_secs }`)
- 결제 준비 확인: `GET /ready` (무료, 페이실리테이터 연결·네트워크·`feePayer` 확인 후 `200` 또는 `503`)
- 무료 카탈로그 · 디렉터리 · 통계: `GET /` · `GET /directory` · `GET /stats` (공급사별 거래액·부두 수수료·미정산 잔액 포함)
- 공급사 정산 관리(토큰 필수): `GET /settlements` · `POST /settlements/payout` · `POST /settlements/flush`, 실행 중인 서버 대상 CLI `ADMIN_API_TOKEN=... npm run payout -- --server http://127.0.0.1:4021 --dry-run` / `--execute` (오프라인 파일 정산은 서버 정지 후 `LEDGER_FILE=...`)
