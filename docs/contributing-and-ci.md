# Contributing & CI/CD / Contribuire e CI/CD

## Local Verification Commands

Run the full check suite locally before committing or opening a pull request:

```bash
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

### Automated Unit Test Coverage

| Module | What Is Tested |
| --- | --- |
| `models` | `slugify()` normalization, `VersionSpec::format_package_arg()` for unscoped & `@scope/pkg` names |
| `license` | Embedded `LICENSE`/`LICENSE.it` content verification, Clause 3 `< 7 days` TTL bounds & future-timestamp rejection |
| `i18n` | POSIX/BCP-47 locale parsing (`it`, `it_IT.UTF-8`, `it-CH`, `en_US`), preference override, EN/IT key coverage |
| `storage` | Atomic `config.toml` & `apps.json` round-trips, `.pid` file write/read/remove in isolated temp directories |
| `scanner` | `package.json` parsing (string & object `bin` fields), `_npx` cache scanning, global `node_modules`, AppImage cleanup/scanning, non-destructive catalog merging |
| `launcher` | Linux `#!/bin/sh` wrapper + `.desktop`, Windows `.cmd`/`.vbs` silent wrapper, macOS `Info.plist` + `.app` script, full create/detect/remove lifecycle (`mslnk` `.lnk` tested on Windows) |
| `process_manager` | `/proc/net/tcp` & `/proc/net/tcp6` `TCP_LISTEN` (`0A`) parsing, `socket:[inode]` parsing, primary HTTP port heuristics, BFS process subtree traversal |
| `updater` | Direct `.AppImage` vs GitHub Repo/Releases URL classification, architecture-aware asset selection (`x86_64` / `aarch64`) |
| `tray` | 32×32 RGBA icon generation & RGBA-to-ARGB32 big-endian conversion |

---

## GitHub Actions Pipelines (`.github/workflows/`)

- **`ci.yml`:** Runs on every push and PR to `main` across **`ubuntu-latest`**, **`windows-latest`**, and **`macos-latest`**: formatting check, `cargo check`, `cargo clippy -- -D warnings`, `cargo test`, plus an explicit **PEFL v1.0 compliance job** checking `LICENSE`, `LICENSE.it`, `NOTICE.md`, `Cargo.toml` metadata, and source file headers.
- **`release.yml`:** Triggered on pushes to `main` (auto-detecting `v<version>` from `Cargo.toml`), on `v*` tags (always forcing a full rebuild), or via manual `workflow_dispatch` (with an optional `force_all` input). The `resolve-release` job runs the PEFL v1.0 compliance check and inspects the target GitHub Release so only platforms with missing assets are built (re-running after a partial outage or queued runner skips already-published OSes). Each OS job (`build-linux`, `build-windows`, `build-macos`) runs formatting/clippy/test quality gates, builds and packages its binaries with `LICENSE`, `LICENSE.it`, `NOTICE.md`, `NOTICE_IT.md`, and `README.md` (plus `PRIVACY.md` in Windows packages), signs keyless **GitHub Artifact Attestations (OIDC / Sigstore)** via `actions/attest-build-provenance@v4` (requiring `id-token: write` and `attestations: write`; verifiable with `gh attestation verify <file> --owner RubensRainelli`), and publishes immediately via [`.github/scripts/publish-release-assets.sh`](../.github/scripts/publish-release-assets.sh), which creates the release race-safely and regenerates `SHA256SUMS.txt` with retry logic. On Windows, [`build.rs`](../build.rs) embeds [`assets/simple-app-manager.ico`](../assets/simple-app-manager.ico) and PE version metadata via `winresource`, [Inno Setup 6](../packaging/windows/simple-app-manager.iss) compiles `SimpleAppManager-windows-x86_64-setup.exe` alongside the portable `.zip`, and when both repository secrets `WINDOWS_PFX_BASE64` and `WINDOWS_PFX_PASSWORD` are configured, both the `.exe` binary and the setup installer are Authenticode-signed with SHA-256 + DigiCert timestamping (otherwise they are built unsigned cleanly). After `build-windows` succeeds, the independent **`publish-winget`** job computes the installer SHA-256, generates WinGet `1.28.0` manifests (`en-US` and `it-IT`) via [`.github/scripts/generate-winget-manifests.sh`](../.github/scripts/generate-winget-manifests.sh), uploads them as the `winget-manifests` artifact, and—when `WINGET_GITHUB_TOKEN` is set—opens or skips a PR against `microsoft/winget-pkgs` through the `RubensRainelli/winget-pkgs` fork. A final `finalize-checksums` job performs a single-writer `--checksums-only` pass after any successful OS job.
- **`docs.yml`:** Validates documentation structure & links on every `docs/` or `README.md` change and deploys `docs/` to **GitHub Pages** automatically via Jekyll when GitHub Pages is enabled on the repository.
