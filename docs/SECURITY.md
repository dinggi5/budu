# 보안 정책 (Security Policy)

부두(Budu)는 사용자 기기 안에서만 개인키를 보관·서명하는 비수탁 로컬 지갑입니다. 보안 취약점 제보 방법과 지원 버전을 안내합니다.

## 지원 버전

| 버전 | 보안 업데이트 지원 |
| :--- | :---: |
| `1.7.x` | 지원 |
| `< 1.7.0` | 미지원 (최신 버전 업그레이드 권장) |

## 보안 취약점 제보

취약점을 발견하신 경우 공개 이슈에 올리지 마시고, [**GitHub Security Advisories (비공개 제보)**](https://github.com/dinggi5/budu/security/advisories/new)를 통해 비공개로 제보해 주세요.

- 제보 시 영향 버전, OS(macOS / Windows), 재현 절차, 예상 영향 범위를 함께 적어 주시면 빠르게 확인하고 대응할 수 있습니다.
- 패치 배포 전까지 취약점 세부 내용의 공개를 보류하는 책임 있는 공개(Coordinated Vulnerability Disclosure)를 권장합니다.

## 보안 아키텍처 · 공격 테스트 · 한계

위협 모델, 다층 방어 설계, 공격 시나리오별 자동 차단 테스트 기록과 현재 남아 있는 한계는 **GitHub Wiki**에 상세히 정리해 두었습니다.

- [**보안 모델 · 다층 방어 · 남아 있는 한계 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Model)
- [**공격 시나리오 차단 테스트 B01–B19 · CI 562건 (Wiki)**](https://github.com/dinggi5/budu/wiki/Security-Test-Matrix)
- [**위임장 · 원천 증빙 · X25519 기밀 첨부 · 웹 검증기 (Wiki)**](https://github.com/dinggi5/budu/wiki/Identity-Verification-and-Privacy)
- [**릴리스 서명 및 코드 서명 정책 (`docs/CODE-SIGNING-POLICY.md`)**](CODE-SIGNING-POLICY.md)

---

## Security Policy (English Summary)

- **Supported Versions:** Only the latest `1.7.x` release line receives security fixes.
- **Private Reporting:** Please report security vulnerabilities privately via [GitHub Security Advisories](https://github.com/dinggi5/budu/security/advisories/new) rather than opening a public issue.
- **Threat Model & Test Matrix:** Full trust boundaries, defense layers, attack test results (B01–B19, 562 automated CI tests), and known limitations are documented in the [Budu GitHub Wiki](https://github.com/dinggi5/budu/wiki/Security-Model).
- **Binary Verification:** See [Code Signing Policy](CODE-SIGNING-POLICY.md) for macOS notarization and Windows release verification details.
