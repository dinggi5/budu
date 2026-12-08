# 배포본 만들기 (서명 · 공증)

> **문서 안내:** 개발·CI 검증·배포 전체 안내는 [**GitHub Wiki — 개발 · CI 검증 · 배포 및 서명**](https://github.com/dinggi5/budu/wiki/Build-and-Release)에서도 보실 수 있습니다.

배포 DMG 는 `scripts/release.sh` 한 줄로 만든다: 검사 → 컴파일 → Developer ID 서명(앱·사이드카 `budu-mcp`) → 애플 공증 → 스테이플 → DMG 서명·공증 → Gatekeeper 확인.
서명 인증서가 Apple Developer 계정 주인의 것이라 **계정 주인의 맥에서만** 돈다.

## 1회 설정

1. **Developer ID Application 인증서** — Xcode → Settings → Accounts → Manage Certificates → `+` → *Developer ID Application*.
   확인: `security find-identity -v -p codesigning` 에 `Developer ID Application: 이름 (팀ID)` 가 보이면 된다.
2. **공증 자격증명 = API 키** — [App Store Connect → 사용자 및 액세스 → 통합 → App Store Connect API](https://appstoreconnect.apple.com/access/integrations/api) 에서
   *Developer* 역할 키를 만들고 `.p8` 을 받는다(한 번만 받을 수 있다). `~/.appstoreconnect/private_keys/` 에 두고 `chmod 600`.
   앱 전용 암호 방식은 받지 않는다 — 공증 대기 동안 암호가 프로세스 인자로 `ps` 에 보인다.
3. **자격증명 파일**:

   ```bash
   cp scripts/release.env.example scripts/release.env && chmod 600 scripts/release.env
   ```

   값을 채운다. 이 파일은 `.gitignore` 로 빠진다 — 커밋하지 않는다(인증서 이름에 법적 실명이 들어간다).

## 만들기

```bash
./scripts/release.sh --no-notarize
```

서명까지만 — 처음 한 번 파이프라인 점검용. 통과하면:

```bash
./scripts/release.sh
```

공증까지 해서 `release/Budu-<버전>.dmg` 를 만든다(공증 대기 수 분). 리뷰가 끝나 `main` 에 머지·푸시한 커밋에서:

```bash
./scripts/release.sh --publish --notes release/notes.md
```

GitHub 릴리스를 만들고(태그 `v<버전>` 은 `gh` 가 그 커밋에 만든다) DMG 를 올린다.

## 릴리스 노트

`--publish` 는 `--notes <파일>` 없이는 **빌드 전에** 멈춘다 — 노트를 빠뜨린 채 올라가는 걸 막는다.
파일엔 사용자에게 보일 «업데이트» 줄만 쓴다. 제목 · 소개 · «설치»(DMG 이름 · 공증 안내 · README · SHA-256)는 스크립트가 채운다.
`release/` 는 커밋되지 않으니 거기 두면 작업 트리가 깨끗한 채로 쓸 수 있다. 상대 경로는 **저장소 루트 기준**이다(스크립트가 먼저 루트로 옮겨 간다).

```markdown
- 절약: 이미 결제한 데이터를 신선도 동안 보관 — 다시 부르면 0원
- AI 연결: Antigravity 가 연결 직후 끊기던 문제 수정
---
- 쓰던 분은 업데이트 뒤 AI 연결에서 «다시 등록» 을 누르세요
```

- `- ` 로 시작하는 줄이 하나 이상 있어야 한다.
- `---` 줄은 선택 — 그 아래 줄은 «설치» 목록에 덧붙는다(업데이트 뒤 사용자가 할 일 등).
- 줄은 1.1.x 릴리스처럼 «무엇이 · 어떻게» 한 줄로. 내부 용어(파일 이름 · PR 번호)는 빼고 화면에 보이는 말로.

## 스크립트가 지키는 것

- **버전 다섯 곳이 같다**: `package.json` · `src-tauri/tauri.conf.json` · `src-tauri/Cargo.toml` · `packages/budu-mcp/Cargo.toml` · `packages/budu-shared/Cargo.toml`.
- **커밋된 소스만**: 작업 트리가 더러우면 멈추고, 빌드 도중 HEAD·트리가 바뀌면 산출물을 버린다.
- **자격증명은 번들 단계에만**: 컴파일(cargo·npm)은 자격증명 없이 먼저 끝내고, `tauri bundle` 한 번과 `notarytool` 에만 싣는다.
  번들 단계는 `beforeBuildCommand` 를 꺼서 자격증명이 실린 환경에서 npm·cargo 가 돌지 않는다.
- **서명 검사**: 앱과 사이드카 둘 다 Developer ID · 하드닝 런타임 · 보안 타임스탬프. 하드닝 런타임 아래에서 사이드카가 실제로 뜨는지(시그널로 죽지 않는지).
- **공증 검사**: 앱·DMG 둘 다 `stapler validate` + `spctl` 통과.

## 하드닝 런타임과 권한(entitlements)

부두는 따로 entitlements 를 주지 않는다. 키는 키체인이 아니라 `~/.budu` 의 암호화 파일이고, 웹뷰(WKWebView)는 별도 프로세스라
JIT 권한이 필요 없으며, 사이드카는 같은 팀 ID 로 서명돼 라이브러리 검증을 통과한다. 키체인·Touch ID 를 쓰게 되면(예정) 그때 다시 본다.

## Windows 배포본 (NSIS · 미서명)

Windows 설치본(`Budu-<버전>-x64-setup.exe`)과 체크섬(`Budu-<버전>-x64-setup.exe.sha256`)은 GitHub Actions(`windows-latest`)에서 빌드한다. 설정은 `src-tauri/tauri.windows.conf.json` 에 있다(현재 사용자 범위 `%LOCALAPPDATA%\Budu\` 설치 · 관리자 권한 불필요 · WebView2 부트스트래퍼 자동 설치).

### 자동 · 수동 빌드

- **릴리스 자동 첨부**: macOS `scripts/release.sh --publish` 로 `v<버전>` GitHub 릴리스를 게시하면 `.github/workflows/build-windows.yml` 이 자동으로 돌아 NSIS 설치본과 `.sha256` 파일을 해당 릴리스 에셋으로 첨부한다.
- **수동 빌드**: GitHub Actions → **build-windows** → **Run workflow** 로 아티팩트만 먼저 만들어 확인할 수 있다. 선택 입력 `release_tag`(예: `v1.5.0`)를 채우면 해당 릴리스에 바로 첨부한다.
- **로컬 Windows PC 빌드**:

  ```powershell
  npm ci
  npm run check
  npx tauri build --bundles nsis
  ```

  산출물은 `src-tauri\target\release\bundle\nsis\` 에 생긴다.

### 설치 및 미서명 SmartScreen 실행 안내

현재 Windows 설치본은 **미서명** 빌드다(코드 서명 연동은 [코드 서명 정책](CODE-SIGNING-POLICY.md) 기준 승인 대기 · Phase 2 예정).

1. 설치 전 무결성을 확인하려면 PowerShell 에서 SHA-256 을 대조한다:

   ```powershell
   Get-FileHash .\Budu-<버전>-x64-setup.exe -Algorithm SHA256
   ```

   출력된 해시가 릴리스의 `Budu-<버전>-x64-setup.exe.sha256` 값과 같아야 한다.
2. 설치 파일을 처음 실행하면 Windows Defender SmartScreen **«Windows의 PC 보호»** 창이 뜰 수 있다.
3. **«추가 정보»** 를 누른 뒤 **«실행»** 을 눌러 설치를 진행한다.
