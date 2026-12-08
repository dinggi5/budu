# budu-port

부산항 데이터 게이트웨이입니다.
- **무료 공공 원본 (`0 USDC`)**: `/wave`(기상청 파고·풍속), `/tide`(국립해양조사원 조석예보 · 공공누리 제1유형), `/congestion`(해양수산부 선박운항정보 Port-MIS 자체 집계) — 모든 응답에 공식 기관 출처(`attribution` · `source_url`) 포함.
- **유료 가공 브리핑 (`0.06 USDC`, x402 솔라나 USDC)**: `/busan-arrival-brief` — 파고·조석(익일 자정 포함)·혼잡 3종을 융합해 **기상·파고 위험등급 · 다음 만조/간조 남은 시간 · 정박지 혼잡 판단 · 입항 지연·체선(Demurrage) 리스크 등급(`advisory`)** 과 공식 `attribution`, 원천 `meta_receipt`(`source_hash` · `verify_url`)를 제공합니다.
- **업스트림 캐시·동시 요청 병합**: 공공 API 실데이터 응답은 신선도(`FRESH_SECS`) 안에서 메모리 캐시 및 동시 요청 병합(singleflight)되어, 무료 경로 호출이 유료 브리핑의 공공 API 일일 할당량을 소진하지 않도록 보호합니다.

## 환경변수

| 변수 | 기본값 | 설명 |
|---|---|---|
| `NETWORK` | `devnet` | `devnet` 또는 `mainnet` (`solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp`) |
| `PAY_TO` | (데브넷만 `.seller-devnet.json`) | USDC 를 받을 솔라나 주소 (**메인넷에서는 필수** — 운영 지갑 또는 Mainnet Squads v4 Vault PDA) |
| `FACILITATOR_URL` | 데브넷 `https://x402.org/facilitator`<br>메인넷 `https://facilitator.payai.network` | x402 검증·정산 페이실리테이터 HTTPS URL |
| `PAYAI_API_KEY_ID` | 없음 | PayAI 머천트 API 키 ID (`PAYAI_API_KEY_SECRET` 과 함께 설정 시 120초 Ed25519 JWT 자동 발급·갱신) |
| `PAYAI_API_KEY_SECRET` | 없음 | PayAI Ed25519 비밀키(PKCS#8 DER base64, 선택적 `payai_sk_` 접두 지원) |
| `FACILITATOR_API_KEY` | 없음 | 고정 Bearer 인증을 쓰는 **비-PayAI** 페이실리테이터용 API 키 |
| `FACILITATOR_AUTH_HEADER` | 없음 | **비-PayAI** 페이실리테이터용 `Authorization` 헤더 원문(`FACILITATOR_API_KEY`보다 우선) |
| `PUBLIC_URL` | 없음 | 리버스 프록시(Cloud Run 등) 뒤에서 402 결제 요청서(`resource`)에 실을 공개 HTTPS 오리진(예: `https://budu-port-xxxx.a.run.app`) |
| `TRUST_PROXY` | 없음 | Express `trust proxy` 설정(Cloud Run 배포 시 `1` 권장) |
| `KMA_AUTH_KEY` | 없음(샘플) | 기상청 API허브 인증키 (`/wave`, `/busan-arrival-brief`) |
| `DATA_GO_KR_KEY` | 없음(샘플) | 공공데이터포털 인증키 (`/tide` `15156018`, `/congestion` `15006353`, `/busan-arrival-brief`) |
| `CHARGE_PUBLIC_RAW` | 미설정(무료) | `1` 설정 시 하위 호환 데브넷 테스트용으로 `/wave`·`/tide`·`/congestion`도 x402 과금 활성화(상시 운영 시 비워 둠) |
| `ORG_DOMAIN` | 없음 | `/directory` 에 표시할 게이트웨이 운영 도메인(예: `budu-port-xxxx.a.run.app`) |
| `ORG_NAME` | `부두 부산항 데이터 게이트웨이 · Budu Port` | `GET /.well-known/budu.json` 에 표시할 운영 기관 이름 |
| `ORG_BIZ_NO` / `ORG_LEI` | 없음 | 선택적 사업자등록번호 / LEI (`/.well-known/budu.json` 포함) |
| `HOST` | `0.0.0.0` | 바인딩 주소 |
| `PORT` | `4021` | 리슨 포트 (`0`~`65535`, Cloud Run은 자동으로 `8080` 주입) |
| `SHUTDOWN_GRACE_MS` | `8500` | `SIGTERM`/`SIGINT` 수신 후 진행 중 요청·정산을 기다리는 유예 시간(ms, `1000`~`60000`). Cloud Run 10초 `SIGKILL` 유예 안에 종료·flush를 마치도록 8.5초 기본값 사용 |
| `SUPPLIERS_FILE` | 없음 | 입점 민간 공급사 레지스트리 JSON 파일 경로 (등록 무료 · 기본 수수료 10% · 도메인 인증 시 첫 100 USDC/90일 0%) |
| `LEDGER_FILE` | 없음(메모리) | 성사 거래 수수료 및 공급사 정산 내역 영속 원장 JSON 파일 경로 (**외부 공급사 등록 시 필수**, 단일 프로세스 `.lock` 보호) |
| `ALLOW_MEMORY_LEDGER` | 없음 | `1` 설정 시 **데브넷·로컬 테스트 전용**으로 외부 공급사 메모리 원장 허용(**메인넷 외부 공급사 운영에서는 절대 설정 금지**) |
| `ADMIN_API_TOKEN` | 없음(비활성) | `/settlements`, `/settlements/payout`, `/settlements/flush` 관리자 API Bearer 토큰 (미설정 시 403 차단) |
| `GATEWAY_SIGNER_FILE` | 없음 | 온체인 USDC 일괄 정산(`POST /settlements/payout` 또는 오프라인 CLI `--execute`) 시 사용할 게이트웨이 서명 키 JSON 경로 (`PAY_TO` 일치 검증) |

### 메인넷 운영 체크리스트
- **페이실리테이터(PayAI)**: 기본값 `https://facilitator.payai.network` 는 `x402` v2 `exact` 스킴과 구매자 SOL 가스비 대납(feePayer)을 지원합니다. 초기 무료 크레딧 소진 후에는 PayAI 대시보드에서 키를 발급받아 `PAYAI_API_KEY_ID` 와 `PAYAI_API_KEY_SECRET` 을 설정하세요(단기 Ed25519 JWT 로 자동 서명되며, 비밀키 원문을 Bearer 로 전송하지 않습니다).
- **수취 주소(`PAY_TO`)의 USDC 토큰 계정(ATA)**: 새 지갑 주소에 메인넷 USDC ATA가 없으면 구매자 지갑이 결제 전에 중단합니다. 배포 전에 `PAY_TO` 주소로 소액(예: 0.01 USDC)을 한 번 받아 USDC 계정을 열어 두세요.
- **도메인 신원(`/.well-known/budu.json`)과 검증 대상 구분**:
  - `budu-port`가 직접 서빙하는 `GET /.well-known/budu.json`(CORS `*`)에는 <strong>판매자 수취 주소(<code>payTo</code>)</strong>가 실립니다. 이 파일은 <strong>부두 앱 데이터 디렉터리 «도메인 확인»</strong>(공급사 도메인과 수취 주소 일치 검증)에 사용됩니다.
  - 반면 웹 검증기 <strong><code>Budu Verify</code>의 기관 확인</strong>은 <strong>결제자 지갑(<code>tx.payer</code>, 구매 기업)</strong>을 구매 기업의 `https://<구매기업도메인>/.well-known/budu.json`으로 검증하는 기능이며, 판매자 도메인으로 구매자 결제를 검증하는 용도가 아닙니다.
- **회계·원장 운영 주의**:
  - 외부 공급사 없이 부두 단독 브리핑(`/busan-arrival-brief`, 100% `PAY_TO` 직수취)만 운영할 때는 솔라나 온체인 `PAY_TO` 입금 내역이 공식 매출 기록이며, Cloud Run 무상태 컨테이너의 `/stats`·메모리 원장은 인스턴스 재시작·scale-to-zero 시 초기화되는 보조 카운터입니다.
  - 메인넷에 <strong>외부 정산 대상 공급사(<code>SUPPLIERS_FILE</code>)</strong>를 입점시킬 때는 `ALLOW_MEMORY_LEDGER=1`을 절대 켜지 말고, 트랜잭션 ID 중복 제거가 보장되는 영속 저장소(`LEDGER_FILE` 영구 볼륨 또는 공용 DB 원장)와 미완료 정산 대사 절차를 구성한 뒤 운영하세요.
- **부두 앱 기본 디렉터리 반영**: 앱 내장 ID(`budu-port-krpus`)는 보안상 외부 JSON 가져오기로 덮어쓸 수 없습니다. Cloud Run 배포 후 발급된 `https://...a.run.app` 주소와 도메인은 부두 앱 릴리스 시 `src/data/directory.ts` 기본 항목(`base_url`, `org_domain`, `pay_to.mainnet`)에 직접 반영해 배포하세요.

## 로컬 실행

```bash
# 데브넷 (공공 원본 3종 무료 · /busan-arrival-brief 유료)
npm ci
npm run setup-seller
KMA_AUTH_KEY=... DATA_GO_KR_KEY=... npm start

# 메인넷
NETWORK=mainnet \
PAY_TO=<실제_솔라나_지갑_또는_Squads_Vault_PDA> \
KMA_AUTH_KEY=... \
DATA_GO_KR_KEY=... \
npm start
```

## Google Cloud Run 배포 (무상태 · 부두 단독 브리핑 운영)

`Dockerfile`과 `.gcloudignore`(업로드 허용 목록)로 Google Cloud Run에 바로 배포할 수 있습니다.
- **요금·리전 안내**: Cloud Run 월간 Always Free 한도(월 200만 요청 · 18만 vCPU-초 · 36만 GiB-초)는 결제 계정 전체에 **Tier 1 요율 기준 금액 할인**으로 적용됩니다. <strong>서울(<code>asia-northeast3</code>)</strong>은 한국 공공 API 지연이 가장 짧지만 **Tier 2 요율**이므로 무료 할인 소진 속도가 Tier 1보다 약간 빠릅니다(Tier 1 최대 무료 효율이 필요하면 도쿄 `asia-northeast1` 선택 가능).
- **지출 상한 주의**: `--max-instances 1`은 동시 인스턴스 수 상한이지 **월 과금 상한이 아닙니다**. 배포 직후 Google Cloud Console의 **결제 → 예산 및 알림**에서 소액(예: $1·$5) 예산 알림을 함께 설정하세요.

```bash
# 0) 업로드 대상 파일 점검 (.env · .seller-*.json 이 포함되지 않았는지 반드시 확인)
gcloud meta list-files-for-upload ./packages/budu-port

# 1) 최초 배포 (부두 단독 /busan-arrival-brief 운영 — ALLOW_MEMORY_LEDGER 미설정 유지)
gcloud run deploy budu-port \
  --source ./packages/budu-port \
  --region asia-northeast3 \
  --allow-unauthenticated \
  --memory 256Mi \
  --cpu 1 \
  --min-instances 0 \
  --max-instances 1 \
  --timeout 30 \
  --set-env-vars "NETWORK=mainnet,PAY_TO=<수취_솔라나_주소>,TRUST_PROXY=1" \
  --set-secrets "KMA_AUTH_KEY=KMA_AUTH_KEY:latest,DATA_GO_KR_KEY=DATA_GO_KR_KEY:latest,PAYAI_API_KEY_ID=PAYAI_API_KEY_ID:latest,PAYAI_API_KEY_SECRET=PAYAI_API_KEY_SECRET:latest"

# 2) 발급된 HTTPS URL을 PUBLIC_URL · ORG_DOMAIN 으로 고정
SERVICE_URL=$(gcloud run services describe budu-port --region asia-northeast3 --format 'value(status.url)')
ORG_HOST="${SERVICE_URL#https://}"
gcloud run services update budu-port \
  --region asia-northeast3 \
  --update-env-vars "PUBLIC_URL=${SERVICE_URL},ORG_DOMAIN=${ORG_HOST}"

# 3) 배포 검증
curl -s "${SERVICE_URL}/health"
curl -s "${SERVICE_URL}/ready"
curl -s "${SERVICE_URL}/.well-known/budu.json"
curl -s "${SERVICE_URL}/wave" | head -c 300
curl -i "${SERVICE_URL}/busan-arrival-brief"   # 402 Payment Required + PAYMENT-REQUIRED 헤더 확인
```

- 생존 확인: `GET /health` (무료, `200 { ok: true, network, mode, uptime_secs }`)
- 결제 준비 확인: `GET /ready` (무료, 페이실리테이터 연결·네트워크·`feePayer` 확인 후 `200` 또는 `503`)
- 도메인 신원: `GET /.well-known/budu.json` (무료, 공급사 `payTo` 등록용 · CORS 허용)
- 무료 카탈로그 · 디렉터리 · 통계: `GET /` · `GET /directory` · `GET /stats` (유료 판매 `sold` · 무료 제공 `free_served` · 수수료 원장 `revenue` 포함)
- 공급사 정산 관리(토큰 필수): `GET /settlements` · `POST /settlements/payout` · `POST /settlements/flush`, 실행 중인 서버 대상 CLI `ADMIN_API_TOKEN=... npm run payout -- --server http://127.0.0.1:4021 --dry-run` / `--execute` (오프라인 파일 정산은 서버 정지 후 `LEDGER_FILE=...`)
