# Code Signing Policy

This policy documents how official release binaries of **Budu** (`dinggi5/budu`) are built, verified, and digitally signed.

- **macOS Code Signing:** Official macOS `.dmg` releases are signed with an Apple Developer ID Application certificate (hardened runtime + secure timestamp) and notarized via Apple `notarytool` (see [docs/RELEASE.md](RELEASE.md)).
- **Windows Releases & Integrity:** Official Windows NSIS installers (`Budu-<version>-x64-setup.exe`) are built exclusively from tagged commits on GitHub-hosted `windows-latest` runners with manual `release` environment approval, and published alongside SHA-256 checksums (`.sha256`) and Ed25519 in-app updater signatures (`.sig`). Official Windows Authenticode code signing (e.g., Azure Artifact Signing) is planned for Phase 2.
- **License:** 100% open source under the [MIT License](../LICENSE).

## 1. Team Roles and Responsibilities

Code changes to `main` (source code, dependencies, and build workflows) are validated by automated CI checks (`npm run check`) across macOS and Windows runners.

| Role | Responsibility | GitHub Account(s) |
| :--- | :--- | :--- |
| **Committers** | Author code changes, maintain dependencies, and open pull requests. | `@dinggi5`, `@HJTN` |
| **Reviewers** | Review pull requests, dependency changes, and CI/release workflow changes before merging into `main`. | `@dinggi5`, `@HJTN` |
| **Release Approvers** | Review release artifacts, sign/notarize macOS builds, and approve the GitHub Actions `release` environment for Windows builds. | `@dinggi5` |

All maintainers enforce Multi-Factor Authentication (MFA) on GitHub and release signing accounts.

## 2. Signing Scope and Build Integrity

- **Official Artifacts:** Only official, version-tagged Budu release installers and executables built from public release tags of `https://github.com/dinggi5/budu` (macOS `.dmg` / `.app.tar.gz`, Windows NSIS `.exe`, bundled `budu-mcp` sidecar, and updater `.sig` / `latest.json`).
- **Not Signed / Not Official:** Development snapshots, pull-request previews, locally modified trees, or third-party redistributions.
- **Reproducible CI Pipeline:** Windows release artifacts are built exclusively by [`.github/workflows/build-windows.yml`](../.github/workflows/build-windows.yml) from committed, tagged source code and verified against SHA-256 checksums before attaching to GitHub Releases.
- **Key Isolation:** Apple Developer ID and Tauri updater Ed25519 private keys never enter this repository or CI logs.

## 3. Privacy Policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

Budu is a local, non-custodial wallet desktop application with no central backend server, no user accounts, no telemetry, no analytics, and no crash reporting. Wallet keys, recovery phrases, limits, and payment history remain stored locally on the user's device (`~/.budu`).

All user-initiated external network communication is documented in [PRIVACY.md](../PRIVACY.md):

| Destination | Data Sent | Purpose |
| :--- | :--- | :--- |
| Solana RPC server (user-configurable) | Wallet public address, signed transactions | Balance lookup and transaction submission |
| x402 Seller servers (called by user-connected AI agent) | HTTP API request and x402 payment proof | Paid data retrieval and settlement |
| Solana blockchain | Sender/recipient public addresses, amount, timestamp | On-chain settlement record |
| CoinGecko price API (optional, mainnet only) | Fixed USDC/SOL rate query every 5 min while app is open and Display Currency is enabled (no wallet address or balance sent; disabled when turned off in Settings) | Approximate KRW/USD balance display |

## 4. Verifying Releases and Reporting Issues

Official releases are published only on [GitHub Releases](https://github.com/dinggi5/budu/releases).

- **macOS Gatekeeper verification:**

```bash
spctl --assess --type open --context context:primary-signature --verbose=4 Budu-<version>.dmg
```

- **Windows SHA-256 checksum verification (PowerShell):**

```powershell
Get-FileHash .\Budu-<version>-x64-setup.exe -Algorithm SHA256
```

Compare the output against the matching `Budu-<version>-x64-setup.exe.sha256` file attached to the GitHub Release.

If you suspect a release binary has been tampered with or violates this policy, please report it immediately via [GitHub Issues](https://github.com/dinggi5/budu/issues).
