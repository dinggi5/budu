#!/usr/bin/env bash
#
# Budu 배포본 만들기 — 서명(Developer ID) → 공증 → 스테이플 → 검증 → DMG
#
#   ./scripts/release.sh                 공증된 DMG 한 개 (Apple Silicon)
#   ./scripts/release.sh --no-notarize   서명만 (공증 자격증명 없이 파이프라인 점검용)
#   ./scripts/release.sh --skip-check    npm run check 건너뛰기 (권장하지 않음)
#   ./scripts/release.sh --publish       검증이 통과하면 태그 v<버전> 푸시 + GitHub 릴리스 업로드
#
# 1회 설정은 docs/RELEASE.md. 자격증명은 scripts/release.env(커밋 안 됨)에서 읽는다.
#
# 공증은 애플 서버가 빌드 결과를 검사하고 «티켓» 을 내주는 절차다. staple 이 그 티켓을
# 앱·DMG 에 박아 넣어, 처음 받은 맥이 인터넷 없이도 경고 없이 연다.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

GH_REPO_SLUG="dinggi5/budu"
APP_NAME="Budu"

step() { printf '\n\033[1m▸ %s\033[0m\n' "$*"; }
info() { printf '  %s\n' "$*"; }
warn() { printf '\033[33m  ! %s\033[0m\n' "$*"; }
die()  { printf '\n\033[31m✗ %s\033[0m\n' "$*" >&2; exit 1; }

NOTARIZE=1
RUN_CHECK=1
PUBLISH=0
for arg in "$@"; do
  case "$arg" in
    --no-notarize) NOTARIZE=0 ;;
    --skip-check)  RUN_CHECK=0 ;;
    --publish)     PUBLISH=1 ;;
    -h|--help)     sed -n '3,13p' "$0"; exit 0 ;;
    *) die "모르는 옵션: $arg" ;;
  esac
done
[[ $PUBLISH -eq 1 && $NOTARIZE -eq 0 ]] && die "--publish 는 공증본만 올린다 (--no-notarize 와 같이 못 씀)"

# ── 1. 사전 점검 ────────────────────────────────────────────────────────────
step "사전 점검"

[[ "$(uname)" == "Darwin" ]] || die "맥에서만 돈다"

# 버전은 세 곳이 같아야 한다 — 앱 «정보» 와 사이드카가 보고하는 버전, DMG 이름이 갈리지 않게.
V_PKG="$(node -p "require('./package.json').version")"
V_CONF="$(node -p "require('./src-tauri/tauri.conf.json').version")"
V_APP="$(awk -F'"' '/^version/{print $2; exit}' src-tauri/Cargo.toml)"
V_MCP="$(awk -F'"' '/^version/{print $2; exit}' budu-mcp/Cargo.toml)"
[[ "$V_PKG" == "$V_CONF" && "$V_PKG" == "$V_APP" && "$V_PKG" == "$V_MCP" ]] || die \
  "버전이 어긋난다: package.json $V_PKG · tauri.conf.json $V_CONF · src-tauri $V_APP · budu-mcp $V_MCP"
VERSION="$V_PKG"
info "버전 $VERSION"

# 배포본은 커밋된 소스에서만 — 태그와 산출물이 같은 소스를 가리키게.
[[ -z "$(git status --porcelain)" ]] || { git status --short; die "작업 트리가 깨끗하지 않다. 커밋한 뒤 다시"; }
HEAD_BEFORE="$(git rev-parse HEAD)"
info "커밋 $(git rev-parse --short HEAD)"

if [[ $PUBLISH -eq 1 ]]; then
  git rev-parse -q --verify "refs/tags/v$VERSION" >/dev/null && die "태그 v$VERSION 이 이미 있다. 버전을 올릴 것"
  git ls-remote --exit-code --tags origin "refs/tags/v$VERSION" >/dev/null 2>&1 && die "원격에 태그 v$VERSION 이 이미 있다"
  git fetch -q origin main
  git merge-base --is-ancestor HEAD origin/main || die "이 커밋이 origin/main 에 없다. 머지·푸시한 커밋으로만 배포한다"
  command -v gh >/dev/null || die "gh 가 없다: brew install gh"
fi

ENV_FILE="scripts/release.env"
[[ -f "$ENV_FILE" ]] || die "$ENV_FILE 이 없다. scripts/release.env.example 을 복사해 채울 것 (docs/RELEASE.md)"
[[ "$(stat -f '%Lp' "$ENV_FILE")" == "600" ]] || die "$ENV_FILE 권한이 600 이 아니다:  chmod 600 $ENV_FILE"
# shellcheck disable=SC1090
source "$ENV_FILE"

# 자격증명은 셸 변수로만 들고 환경에서는 지운다. 아래 컴파일(cargo·npm)이 상속받지 않게,
# 번들 단계 한 번과 notarytool 호출에만 다시 싣는다.
CRED_IDENTITY="${APPLE_SIGNING_IDENTITY:-}"
CRED_API_KEY="${APPLE_API_KEY:-}"
CRED_API_ISSUER="${APPLE_API_ISSUER:-}"
CRED_API_KEY_PATH="${APPLE_API_KEY_PATH:-}"
CRED_APPLE_ID="${APPLE_ID:-}"
CRED_PASSWORD="${APPLE_PASSWORD:-}"
CRED_TEAM_ID="${APPLE_TEAM_ID:-}"
unset APPLE_SIGNING_IDENTITY APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID

[[ "$CRED_IDENTITY" == "Developer ID Application:"* ]] || die \
  "APPLE_SIGNING_IDENTITY 는 'Developer ID Application: …' 이어야 한다 (security find-identity -v -p codesigning)"
# 출력을 변수로 받아 본다(`… | grep -q` 는 pipefail 아래서 SIGPIPE 로 거짓 실패할 수 있다).
IDENTITIES="$(security find-identity -v -p codesigning)"
grep -qF "\"$CRED_IDENTITY\"" <<<"$IDENTITIES" || die \
  "키체인에 그 인증서가 없다: $CRED_IDENTITY"
info "서명 인증서 있음"

NOTARY_AUTH=()
BUNDLE_ENV=("APPLE_SIGNING_IDENTITY=$CRED_IDENTITY")
if [[ $NOTARIZE -eq 1 ]]; then
  xcrun notarytool --version >/dev/null 2>&1 || die "notarytool 이 없다 (Xcode 14 이상)"
  if [[ -n "$CRED_API_KEY" ]]; then
    [[ -n "$CRED_API_ISSUER" && -f "$CRED_API_KEY_PATH" ]] || die \
      "API 키 방식은 APPLE_API_KEY · APPLE_API_ISSUER · APPLE_API_KEY_PATH(있는 파일) 셋이 다 있어야 한다"
    NOTARY_AUTH=(--key "$CRED_API_KEY_PATH" --key-id "$CRED_API_KEY" --issuer "$CRED_API_ISSUER")
    BUNDLE_ENV+=("APPLE_API_KEY=$CRED_API_KEY" "APPLE_API_ISSUER=$CRED_API_ISSUER" "APPLE_API_KEY_PATH=$CRED_API_KEY_PATH")
    info "공증: App Store Connect API 키"
  elif [[ -n "$CRED_APPLE_ID" && -n "$CRED_PASSWORD" && -n "$CRED_TEAM_ID" ]]; then
    NOTARY_AUTH=(--apple-id "$CRED_APPLE_ID" --password "$CRED_PASSWORD" --team-id "$CRED_TEAM_ID")
    BUNDLE_ENV+=("APPLE_ID=$CRED_APPLE_ID" "APPLE_PASSWORD=$CRED_PASSWORD" "APPLE_TEAM_ID=$CRED_TEAM_ID")
    info "공증: 앱 전용 암호"
  else
    die "공증 자격증명이 없다. API 키 셋 또는 APPLE_ID·APPLE_PASSWORD·APPLE_TEAM_ID 셋 (docs/RELEASE.md)"
  fi
fi

# ── 2. 검사 ─────────────────────────────────────────────────────────────────
if [[ $RUN_CHECK -eq 1 ]]; then
  step "npm run check"
  npm run check
else
  warn "검사를 건너뛴다 (--skip-check)"
fi

# ── 3. 컴파일 — 자격증명 없이 ───────────────────────────────────────────────
step "사이드카 · 앱 컴파일 (자격증명 없음)"
bash scripts/build-sidecars.sh
npm run tauri build -- --no-bundle

# ── 4. 번들 · 서명 · 공증 — 자격증명은 여기서만 ─────────────────────────────
step "번들 · 서명$([[ $NOTARIZE -eq 1 ]] && echo ' · 공증')"
# 아래에서 beforeBuildCommand 를 껐으니 사이드카 스크립트는 다시 돌지 않는다. STRICT 는 혹시 불려도
# 이미 만든 산출물을 확인만 하고, cargo 를 자격증명 실린 환경에서 새로 돌리지 않는다.
# 훅 자체도 끈다 — 프런트(dist)와 사이드카는 위에서 이미 만들었고, 자격증명이 실린 환경에서
# tsc·vite·npm 플러그인을 다시 돌릴 까닭이 없다.
BUNDLE_ENV+=("BUDU_SIDECARS_STRICT=1")
env "${BUNDLE_ENV[@]}" npm run tauri bundle -- --bundles app --config '{"build":{"beforeBuildCommand":""}}'

[[ "$(git rev-parse HEAD)" == "$HEAD_BEFORE" && -z "$(git status --porcelain)" ]] || die \
  "빌드 도중 HEAD 나 작업 트리가 바뀌었다. 이 산출물이 어느 소스에서 나왔는지 보증할 수 없다"

APP_PATH="src-tauri/target/release/bundle/macos/$APP_NAME.app"
[[ -d "$APP_PATH" ]] || die "앱이 안 나왔다: $APP_PATH"

# ── 5. 앱 검증 ──────────────────────────────────────────────────────────────
step "앱 검증"
codesign --verify --deep --strict --verbose=2 "$APP_PATH" 2>&1 | sed 's/^/  /' \
  || die "서명 검증 실패"

# 서명 정보는 변수로 받아서 본다. `codesign … | grep -q` 는 grep 이 일찍 닫으면 SIGPIPE 로
# 멀쩡한 서명이 실패로 둔갑한다(pipefail).
check_sig() {  # $1 = 경로, $2 = 이름
  local sig
  sig="$(codesign -dvvv "$1" 2>&1)" || die "$2 서명 정보를 못 읽었다"
  grep -qF "Authority=$CRED_IDENTITY" <<<"$sig" || die "$2 이 Developer ID 로 서명되지 않았다"
  grep -q 'flags=.*runtime' <<<"$sig" || die "$2 에 하드닝 런타임이 없다 (공증이 거부된다)"
  grep -q '^Timestamp=' <<<"$sig" || die "$2 서명에 보안 타임스탬프가 없다 (공증이 거부된다)"
  info "$2: Developer ID · 하드닝 런타임 · 타임스탬프"
}
check_sig "$APP_PATH" "앱"
SIDECAR="$APP_PATH/Contents/MacOS/budu-mcp"
[[ -x "$SIDECAR" ]] || die "사이드카가 번들에 없다: $SIDECAR (tauri.conf.json externalBin 확인)"
check_sig "$SIDECAR" "사이드카 budu-mcp"

# 하드닝 런타임 아래에서 사이드카가 실제로 뜨는지. 라이브러리 검증·서명 문제면 커널이
# 시그널로 죽인다(종료 코드 128 이상). stdin 을 막아 두면 MCP 악수가 바로 실패해 1 로 끝난다 —
# 그건 «실행은 됐다» 는 뜻이고, 악수 전에 끝나므로 ~/.budu 에 아무것도 쓰지 않는다.
set +e
perl -e 'alarm 10; exec @ARGV' "$SIDECAR" </dev/null >/dev/null 2>&1
SC_RC=$?
set -e
[[ $SC_RC -lt 128 ]] || die "사이드카가 시그널로 죽었다(종료 코드 $SC_RC) — 하드닝 런타임·서명 문제"
info "사이드카 실행 확인 (종료 코드 $SC_RC)"

if [[ $NOTARIZE -eq 1 ]]; then
  xcrun stapler validate "$APP_PATH" >/dev/null 2>&1 || die "앱에 공증 티켓이 안 붙었다 (위 빌드 로그의 notarytool 출력 확인)"
  spctl -a -t exec -vv "$APP_PATH" 2>&1 | sed 's/^/  /'
  spctl -a -t exec "$APP_PATH" >/dev/null 2>&1 || die "Gatekeeper 가 앱을 거부했다"
  info "앱 공증·스테이플 확인"
fi

# ── 6. DMG — 손으로 (Applications 바로가기 포함) ────────────────────────────
step "DMG"
OUT_DIR="release"
DMG_PATH="$OUT_DIR/$APP_NAME-$VERSION.dmg"
mkdir -p "$OUT_DIR"
rm -f "$DMG_PATH"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
# ditto 는 서명·확장 속성·스테이플 티켓을 그대로 옮긴다(cp -R 은 일부를 잃을 수 있다).
ditto "$APP_PATH" "$STAGE/$APP_NAME.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG_PATH"
codesign --force --timestamp -s "$CRED_IDENTITY" "$DMG_PATH"
codesign --verify --strict "$DMG_PATH" || die "DMG 서명 검증 실패"
info "$DMG_PATH"

if [[ $NOTARIZE -eq 1 ]]; then
  step "DMG 공증"
  xcrun notarytool submit "$DMG_PATH" "${NOTARY_AUTH[@]}" --wait 2>&1 | sed 's/^/  /'
  xcrun stapler staple "$DMG_PATH" 2>&1 | sed 's/^/  /' || die "DMG 에 티켓을 못 박았다 (위 notarytool 결과가 Accepted 인지 확인)"
  xcrun stapler validate "$DMG_PATH" >/dev/null || die "DMG 스테이플 검증 실패"
  spctl -a -t open --context context:primary-signature -vv "$DMG_PATH" 2>&1 | sed 's/^/  /'
  spctl -a -t open --context context:primary-signature "$DMG_PATH" >/dev/null 2>&1 \
    || die "Gatekeeper 가 DMG 를 거부했다"
  info "DMG 공증·스테이플 확인"
fi

SHA="$(shasum -a 256 "$DMG_PATH" | awk '{print $1}')"
SIZE="$(du -h "$DMG_PATH" | cut -f1 | tr -d ' ')"
step "완료"
info "$DMG_PATH  ($SIZE)"
info "SHA-256 $SHA"

# ── 7. 배포 ─────────────────────────────────────────────────────────────────
if [[ $PUBLISH -eq 1 ]]; then
  step "GitHub 릴리스 v$VERSION"
  # 태그 만들기까지 gh 에 맡긴다(--target) — 태그를 먼저 푸시하고 업로드가 실패하면 원격에 태그만 남아
  # 다음 실행이 «태그가 이미 있다» 로 막혔다.
  NOTES="$(mktemp)"
  printf 'Apple 공증본 — 받은 맥에서 경고 없이 열립니다 (Apple Silicon).\n\nSHA-256 `%s`\n' "$SHA" > "$NOTES"
  gh release create "v$VERSION" "$DMG_PATH" --repo "$GH_REPO_SLUG" --target "$HEAD_BEFORE" \
    --title "$APP_NAME $VERSION" --notes-file "$NOTES" --latest \
    || { rm -f "$NOTES"; die "릴리스를 못 만들었다. 남은 것(draft 릴리스·태그)을 확인:  gh release view v$VERSION --repo $GH_REPO_SLUG
     남아 있으면 지운 뒤 다시:  gh release delete v$VERSION --repo $GH_REPO_SLUG --cleanup-tag --yes"; }
  rm -f "$NOTES"
  git fetch -q origin "refs/tags/v$VERSION:refs/tags/v$VERSION" \
    || warn "릴리스는 올라갔다. 로컬 태그만 못 받았다:  git fetch origin tag v$VERSION"
  info "https://github.com/$GH_REPO_SLUG/releases/tag/v$VERSION"
else
  info "올리려면:  ./scripts/release.sh --publish  (머지·푸시한 커밋에서)"
fi
