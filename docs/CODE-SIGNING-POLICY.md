# Code Signing Policy

This policy documents how official release binaries of **Budu** (`dinggi5/budu`) are built, verified, and digitally signed.

- **Windows Code Signing Attribution:** Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/). *(Application pending approval for `v1.5`+ Windows release binaries.)*
- **macOS Code Signing:** Official macOS `.dmg` releases are signed with an Apple Developer ID Application certificate and notarized via Apple `notarytool` (see [docs/RELEASE.md](RELEASE.md)).
- **License:** 100% open source under the [MIT License](../LICENSE) with no proprietary components and no commercial dual-licensing.

## 1. Team Roles and Responsibilities

All changes to `main` (source code, dependencies, build workflows, and this policy) are submitted via pull requests and validated by automated CI checks (`npm run check`) before rebase-merging.

| Role | Responsibility | GitHub Account(s) |
| :--- | :--- | :--- |
| **Committers** | Author code changes, maintain dependencies, and open pull requests. | `@dinggi5`, `@HJTN` |
| **Reviewers** | Review pull requests, dependency changes, and CI/release workflow changes before merging into `main`. | `@dinggi5`, `@HJTN` |
| **Signing Approvers** | Review release artifacts and authorize final signing requests in SignPath before publishing a release. | `@dinggi5` |

All maintainers enforce Multi-Factor Authentication (MFA) on GitHub and SignPath accounts.

## 2. Signing Scope and Build Integrity

- **Signed Artifacts (Windows):** Only official, version-tagged Budu Windows release installers and executables (e.g., NSIS `.exe` installer, `budu.exe`, and bundled `budu-mcp.exe` sidecar) built directly from public release tags of `https://github.com/dinggi5/budu` on GitHub-hosted Actions runners.
- **Not Signed:** Development snapshots, pull-request previews, locally compiled binaries, manually uploaded files, or any external third-party software.
- **Reproducible CI Pipeline:** Windows release artifacts are built exclusively by the public GitHub Actions release workflow from committed, tagged source code and submitted directly from CI to SignPath.
- **Key Isolation:** Code signing private keys are stored solely inside SignPath's Hardware Security Module (HSM) and never enter this repository, CI logs, or developer machines.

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

## 4. Verifying Signatures and Reporting Issues

Once Windows signed releases are published on [GitHub Releases](https://github.com/dinggi5/budu/releases), users can verify the Authenticode signature:

- **Windows File Properties:** Right-click the installer → **Properties** → **Digital Signatures** → confirm the signer is `SignPath Foundation`.
- **PowerShell:**

```powershell
Get-AuthenticodeSignature .\Budu_<version>_x64-setup.exe | Format-List Status, SignerCertificate
```

Expected status: `Valid`.

If you suspect a release binary has been tampered with or violates this policy, please report it immediately via [GitHub Issues](https://github.com/dinggi5/budu/issues).
