#!/usr/bin/env bash
#
# Budu 배포본 만들기 — 서명(Developer ID) → 공증 → 스테이플 → 검증 → DMG
#
#   ./scripts/release.sh                 공증된 DMG 한 개 (Apple Silicon)
#   ./scripts/release.sh --no-notarize   서명만 (공증 자격증명 없이 파이프라인 점검용)
#   ./scripts/release.sh --skip-check    npm run check 건너뛰기 (권장하지 않음)
#   ./scripts/release.sh --publish --notes release/notes.md
#                                        검증이 통과하면 태그 v<버전> 푸시 + GitHub 릴리스 업로드.
#                                        릴리스 노트(소개 · 업데이트 · 설치)는 --notes 파일의 «업데이트» 줄로 조립한다.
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
NOTES_FILE=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-notarize) NOTARIZE=0 ;;
    --skip-check)  RUN_CHECK=0 ;;
    --publish)     PUBLISH=1 ;;
    --notes)       [[ $# -ge 2 ]] || die "--notes 뒤에 파일 경로"; NOTES_FILE="$2"; shift ;;
    --notes=*)     NOTES_FILE="${1#--notes=}" ;;
    -h|--help)     sed -n '3,15p' "$0"; exit 0 ;;
    *) die "모르는 옵션: $1" ;;
  esac
  shift
done
[[ $PUBLISH -eq 1 && $NOTARIZE -eq 0 ]] && die "--publish 는 공증본만 올린다 (--no-notarize 와 같이 못 씀)"
[[ -n "$NOTES_FILE" && $PUBLISH -eq 0 ]] && die "--notes 는 --publish 와 같이 쓴다"

# 릴리스 노트의 «업데이트» 줄 — 빌드·공증(10분 넘게)을 다 돌고 나서 빠진 걸 알면 늦으니 **맨 앞에서** 본다.
# 파일 모양(docs/RELEASE.md «릴리스 노트»):
#   - 바뀐 점 한 줄          ← «업데이트» 목록. `- ` 로 시작하는 줄이 하나 이상 있어야 한다
#   ---                      ← (선택) 이 줄 아래는 «설치» 목록의 공증 안내 뒤에 들어갈 안내
#   - 쓰던 분은 … 하세요
if [[ $PUBLISH -eq 1 ]]; then
  [[ -n "$NOTES_FILE" ]] || die "--publish 에는 --notes <파일> 이 필요하다 — 릴리스 노트 «업데이트» 줄 (docs/RELEASE.md «릴리스 노트»)"
  [[ -f "$NOTES_FILE" ]] || die "노트 파일이 없다: $NOTES_FILE"
  NOTES_UPDATES="$(awk '/^---[[:space:]]*$/{exit} {print}' "$NOTES_FILE")"
  NOTES_INSTALL="$(awk 'f{print} /^---[[:space:]]*$/{f=1}' "$NOTES_FILE")"
  grep -q '^- ' <<<"$NOTES_UPDATES" || die "노트 파일에 «업데이트» 줄(\`- \` 로 시작)이 없다: $NOTES_FILE"
fi

# ── 1. 사전 점검 ────────────────────────────────────────────────────────────
step "사전 점검"

[[ "$(uname)" == "Darwin" ]] || die "맥에서만 돈다"

# 버전은 다섯 곳이 같아야 한다 — 앱 «정보» 와 사이드카가 보고하는 버전, DMG 이름이 갈리지 않게.
V_PKG="$(node -p "require('./package.json').version")"
V_CONF="$(node -p "require('./src-tauri/tauri.conf.json').version")"
V_APP="$(awk -F'"' '/^version/{print $2; exit}' src-tauri/Cargo.toml)"
V_MCP="$(awk -F'"' '/^version/{print $2; exit}' packages/budu-mcp/Cargo.toml)"
V_SHR="$(awk -F'"' '/^version/{print $2; exit}' packages/budu-shared/Cargo.toml)"
[[ "$V_PKG" == "$V_CONF" && "$V_PKG" == "$V_APP" && "$V_PKG" == "$V_MCP" && "$V_PKG" == "$V_SHR" ]] || die \
  "버전이 어긋난다: package.json $V_PKG · tauri.conf.json $V_CONF · src-tauri $V_APP · budu-mcp $V_MCP · budu-shared $V_SHR"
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
CRED_UPDATER_KEY_PATH="${TAURI_SIGNING_PRIVATE_KEY_PATH:-$HOME/.tauri/budu-updater.key}"
CRED_UPDATER_KEY_PASS="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"
unset APPLE_SIGNING_IDENTITY APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID
unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PATH TAURI_SIGNING_PRIVATE_KEY_PASSWORD

HAS_UPDATER_KEY=0
if [[ -f "$CRED_UPDATER_KEY_PATH" ]]; then
  HAS_UPDATER_KEY=1
  info "업데이터 서명 키 있음 ($CRED_UPDATER_KEY_PATH)"
elif [[ $PUBLISH -eq 1 ]]; then
  die "업데이터 서명 키가 없다: $CRED_UPDATER_KEY_PATH (npm run tauri -- signer generate -w \"$CRED_UPDATER_KEY_PATH\" --ci -p '')"
else
  warn "업데이터 서명 키 없음 — DMG 만 생성합니다"
fi

[[ "$CRED_IDENTITY" == "Developer ID Application:"* ]] || die \
  "APPLE_SIGNING_IDENTITY 는 'Developer ID Application: …' 이어야 한다 (security find-identity -v -p codesigning)"
# 출력을 변수로 받아 본다(`… | grep -q` 는 pipefail 아래서 SIGPIPE 로 거짓 실패할 수 있다).
IDENTITIES="$(security find-identity -v -p codesigning)"
grep -qF "\"$CRED_IDENTITY\"" <<<"$IDENTITIES" || die \
  "키체인에 그 인증서가 없다: $CRED_IDENTITY"
info "서명 인증서 있음"

NOTARY_AUTH=()
if [[ $NOTARIZE -eq 1 ]]; then
  xcrun notarytool --version >/dev/null 2>&1 || die "notarytool 이 없다 (Xcode 14 이상)"
  if [[ -n "$CRED_API_KEY" ]]; then
    [[ -n "$CRED_API_ISSUER" && -f "$CRED_API_KEY_PATH" ]] || die \
      "API 키 방식은 APPLE_API_KEY · APPLE_API_ISSUER · APPLE_API_KEY_PATH(있는 파일) 셋이 다 있어야 한다"
    NOTARY_AUTH=(--key "$CRED_API_KEY_PATH" --key-id "$CRED_API_KEY" --issuer "$CRED_API_ISSUER")
    info "공증: App Store Connect API 키"
  else
    # 앱 전용 암호 방식은 받지 않는다 — notarytool·번들러가 암호를 프로세스 인자로 넘겨, 공증 대기 수 분 동안 `ps` 에 보인다.
    die "공증 자격증명이 없다. App Store Connect API 키 셋(APPLE_API_KEY·APPLE_API_ISSUER·APPLE_API_KEY_PATH)이 필요하다 (docs/RELEASE.md)"
  fi
fi

# ── 2. 검사 ─────────────────────────────────────────────────────────────────
if [[ $RUN_CHECK -eq 1 ]]; then
  step "npm run check"
  BUDU_CHECK_STRICT=1 npm run check
else
  warn "검사를 건너뛴다 (--skip-check)"
fi

# ── 3. 컴파일 — 자격증명 없이 ───────────────────────────────────────────────
step "사이드카 · 앱 컴파일 (자격증명 없음)"
bash scripts/build-sidecars.sh
npm run tauri build -- --no-bundle

# ── 4. 번들 · 서명 · 공증 — 자격증명은 여기서만 ─────────────────────────────
step "번들 · 서명$([[ $NOTARIZE -eq 1 ]] && echo ' · 공증')"
# beforeBuildCommand 를 꺼서 자격증명이 실린 환경에서 cargo·tsc·vite 가 다시 돌지 않게 한다.
# 키 경로·암호는 외부 env 프로세스 인자로 넘기지 않고 서브셸 내장 export 로만 자식 환경에 주입한다.
BUNDLE_CFG='{"build":{"beforeBuildCommand":""}}'
[[ $HAS_UPDATER_KEY -eq 1 ]] && BUNDLE_CFG='{"build":{"beforeBuildCommand":""},"bundle":{"createUpdaterArtifacts":true}}'
(
  export APPLE_SIGNING_IDENTITY="$CRED_IDENTITY" BUDU_SIDECARS_STRICT=1
  [[ $NOTARIZE -eq 1 ]] && export APPLE_API_KEY="$CRED_API_KEY" APPLE_API_ISSUER="$CRED_API_ISSUER" APPLE_API_KEY_PATH="$CRED_API_KEY_PATH"
  [[ $HAS_UPDATER_KEY -eq 1 ]] && export TAURI_SIGNING_PRIVATE_KEY="$CRED_UPDATER_KEY_PATH" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$CRED_UPDATER_KEY_PASS"
  npm run tauri bundle -- --bundles app --config "$BUNDLE_CFG"
)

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
APP_EXEC="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$APP_PATH/Contents/Info.plist")"
APP_ARCH="$(lipo -archs "$APP_PATH/Contents/MacOS/$APP_EXEC")"
SC_ARCH="$(lipo -archs "$SIDECAR")"
[[ "$APP_ARCH" == "arm64" && "$SC_ARCH" == "arm64" ]] || die "Apple Silicon(arm64) 전용 빌드여야 한다 (app=$APP_ARCH, sidecar=$SC_ARCH)"
info "아키텍처: arm64 (앱 · 사이드카)"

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

# ── 6. DMG — 손으로 (Applications 바로가기 + 600×380 배경·아이콘 배치) ──────
step "DMG"
OUT_DIR="release"
DMG_PATH="$OUT_DIR/$APP_NAME-$VERSION.dmg"
DMG_BG="scripts/dmg-bg.tiff"
mkdir -p "$OUT_DIR"
rm -f "$DMG_PATH"
DMG_TMP="$(mktemp -d)"
STAGE="$DMG_TMP/stage"
RW_DMG="$DMG_TMP/rw.dmg"
mkdir -p "$STAGE"
DMG_DEV=""
cleanup_dmg() {
  if [[ -n "${DMG_DEV:-}" ]]; then
    hdiutil detach "$DMG_DEV" -quiet 2>/dev/null || hdiutil detach "$DMG_DEV" -force -quiet 2>/dev/null || true
  fi
  rm -rf "$DMG_TMP"
}
trap cleanup_dmg EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# ditto 는 서명·확장 속성·스테이플 티켓을 그대로 옮긴다(cp -R 은 일부를 잃을 수 있다).
ditto "$APP_PATH" "$STAGE/$APP_NAME.app"
ln -s /Applications "$STAGE/Applications"

if [[ -f "$DMG_BG" ]]; then
  [[ ! -e "/Volumes/$APP_NAME" ]] || die "/Volumes/$APP_NAME 이 이미 마운트돼 있습니다. 추출(eject) 후 다시 실행하세요"
  mkdir -p "$STAGE/.background"
  cp "$DMG_BG" "$STAGE/.background/dmg-bg.tiff"
  # 1) HFS+ 읽기/쓰기(UDRW) 이미지 생성 → 마운트 → Finder .DS_Store 배치 기록 → UDZO 압축
  hdiutil create -quiet -fs HFS+ -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDRW "$RW_DMG"
  ATTACH_OUT="$(hdiutil attach -readwrite -noverify -noautoopen "$RW_DMG")"
  DMG_DEV="$(awk '/\/Volumes\//{print $1; exit}' <<<"$ATTACH_OUT")"
  MOUNT_DIR="$(awk -F'\t' '/\/Volumes\//{print $NF; exit}' <<<"$ATTACH_OUT")"
  [[ -n "$DMG_DEV" && -d "$MOUNT_DIR" ]] || die "임시 DMG 마운트 실패"

  # Finder 창 레이아웃(600×380 콘텐츠 + 28pt 제목 막대 = 600×408).
  # GUI 없는 환경이나 자동화 권한 미허용 시 무한 대기를 막기 위해 45초 상한을 건다.
  if perl -e 'alarm 45; exec @ARGV' osascript - "$MOUNT_DIR" "$APP_NAME" <<'APPLESCRIPT'
on run argv
  set mountDir to item 1 of argv
  set appName to item 2 of argv
  set volAlias to (POSIX file mountDir) as alias
  tell application "Finder"
    set volDisk to disk of volAlias
    open volDisk
    set win to container window of volDisk
    set current view of win to icon view
    set toolbar visible of win to false
    set statusbar visible of win to false
    set bounds of win to {200, 140, 800, 548}
    set opts to icon view options of win
    set arrangement of opts to not arranged
    set icon size of opts to 104
    set text size of opts to 13
    set background picture of opts to file ".background:dmg-bg.tiff" of volDisk
    set position of item (appName & ".app") of win to {172, 172}
    set position of item "Applications" of win to {428, 172}
    update volDisk without registering applications
    close win
    delay 1
  end tell
end run
APPLESCRIPT
  then
    # Finder 가 창을 닫은 뒤 .DS_Store 를 디스크에 비동기로 쓰는 시간을 기다린다.
    for _ in 1 2 3 4 5; do
      [[ -s "$MOUNT_DIR/.DS_Store" ]] && break
      sleep 1
    done
    info "DMG 창 레이아웃 적용 (600×380 · Budu → Applications)"
  else
    [[ $PUBLISH -eq 0 ]] || die "Finder 레이아웃 적용 실패 — --publish 는 꾸며진 DMG 만 올린다 (Finder 자동화 권한 확인)"
    warn "Finder 레이아웃 적용 건너뜀 (GUI 세션 없음 또는 Finder 자동화 권한 미허용)"
  fi

  sync
  DETACHED=0
  for _ in 1 2 3; do
    if hdiutil detach "$DMG_DEV" -quiet 2>/dev/null; then
      DETACHED=1
      break
    fi
    sleep 1
  done
  [[ $DETACHED -eq 1 ]] || hdiutil detach "$DMG_DEV" -force -quiet
  DMG_DEV=""
  hdiutil convert -quiet "$RW_DMG" -format UDZO -imagekey zlib-level=9 -o "$DMG_PATH"
else
  hdiutil create -quiet -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$DMG_PATH"
fi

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

TAR_PATH=""
SIG_PATH=""
LATEST_JSON=""
if [[ $HAS_UPDATER_KEY -eq 1 ]]; then
  step "업데이터 패키지 (.app.tar.gz · .sig · latest.json)"
  RAW_TAR="src-tauri/target/release/bundle/macos/$APP_NAME.app.tar.gz"
  RAW_SIG="$RAW_TAR.sig"
  [[ -s "$RAW_TAR" && -s "$RAW_SIG" ]] || die "업데이터 산출물이 안 나왔다: $RAW_TAR / $RAW_SIG"
  TAR_PATH="$OUT_DIR/$APP_NAME-$VERSION-aarch64.app.tar.gz"
  SIG_PATH="$TAR_PATH.sig"
  LATEST_JSON="$OUT_DIR/latest.json"
  cp -f "$RAW_TAR" "$TAR_PATH"
  cp -f "$RAW_SIG" "$SIG_PATH"
  node scripts/verify-updater-sig.mjs "$TAR_PATH" "$SIG_PATH" "$VERSION" \
    || die "업데이터 서명 검증 실패 — tauri.conf.json 의 공개키와 서명 키가 일치하는지 확인하십시오"
  UPDATER_NOTES="${NOTES_UPDATES:-Budu $VERSION}"
  node -e '
    const fs = require("node:fs");
    const [version, notes, sigPath, repo, tarName, outPath] = process.argv.slice(1);
    const sig = fs.readFileSync(sigPath, "utf8").trim();
    const manifest = {
      version,
      notes: notes.trim(),
      pub_date: new Date().toISOString(),
      platforms: {
        "darwin-aarch64": {
          signature: sig,
          url: `https://github.com/${repo}/releases/download/v${version}/${tarName}`,
        },
      },
    };
    fs.writeFileSync(outPath, JSON.stringify(manifest, null, 2) + "\n");
  ' "$VERSION" "$UPDATER_NOTES" "$SIG_PATH" "$GH_REPO_SLUG" "$(basename "$TAR_PATH")" "$LATEST_JSON"
  info "$TAR_PATH"
  info "$LATEST_JSON"
fi

step "완료"
info "$DMG_PATH  ($SIZE)"
info "SHA-256 $SHA"

# ── 7. 배포 ─────────────────────────────────────────────────────────────────
if [[ $PUBLISH -eq 1 ]]; then
  step "GitHub 릴리스 v$VERSION"
  NOTES="$(mktemp)"
  {
    printf '부두(Budu) %s\n\n' "$VERSION"
    printf "'부두'는 부산항 업무를 하는 AI 에이전트 전용 솔라나 블록체인 지갑입니다. AI 에이전트가 '부두'의 x402 결제 기능을 통해 USDC 등 스테이블 코인을 지불하여 부산항 무역에 필요한 데이터를 호출할 수 있습니다.\n\n"
    printf '**업데이트**\n%s\n\n' "$(sed -e '/^[[:space:]]*$/d' <<<"$NOTES_UPDATES")"
    printf '**설치**\n'
    printf -- '- `%s` 를 열고 %s 를 응용 프로그램 폴더로 옮기세요.\n' "$(basename "$DMG_PATH")" "$APP_NAME"
    printf -- '- Apple 공증 빌드라 처음 열 때도 경고 없이 열립니다. (Apple Silicon)\n'
    [[ -n "$(sed -e '/^[[:space:]]*$/d' <<<"$NOTES_INSTALL")" ]] && printf '%s\n' "$(sed -e '/^[[:space:]]*$/d' <<<"$NOTES_INSTALL")"
    printf -- '- 자세한 안내는 [README](https://github.com/%s#readme).\n' "$GH_REPO_SLUG"
    printf -- '- SHA-256 `%s`\n' "$SHA"
  } > "$NOTES"
  RELEASE_ASSETS=("$DMG_PATH")
  [[ -n "$TAR_PATH" ]] && RELEASE_ASSETS+=("$TAR_PATH" "$SIG_PATH" "$LATEST_JSON")
  gh release create "v$VERSION" "${RELEASE_ASSETS[@]}" --repo "$GH_REPO_SLUG" --target "$HEAD_BEFORE" \
    --title "$APP_NAME $VERSION" --notes-file "$NOTES" --latest \
    || { rm -f "$NOTES"; die "릴리스를 못 만들었다. 남은 것(draft 릴리스·태그)을 확인:  gh release view v$VERSION --repo $GH_REPO_SLUG
     남아 있으면 지운 뒤 다시:  gh release delete v$VERSION --repo $GH_REPO_SLUG --cleanup-tag --yes"; }
  rm -f "$NOTES"
  git fetch -q origin "refs/tags/v$VERSION:refs/tags/v$VERSION" \
    || warn "릴리스는 올라갔다. 로컬 태그만 못 받았다:  git fetch origin tag v$VERSION"
  info "https://github.com/$GH_REPO_SLUG/releases/tag/v$VERSION"
else
  info "올리려면:  ./scripts/release.sh --publish --notes release/notes.md  (머지·푸시한 커밋에서)"
fi
