# Contributing to Simple App Manager / Contribuire a Simple App Manager

Thank you for helping improve **Simple App Manager** (`https://github.com/RubensRainelli/simple-app-manager`)!  
Grazie per il tuo contributo a **Simple App Manager** (`https://github.com/RubensRainelli/simple-app-manager`)!

---

## 📜 Mandatory PEFL v1.0 Rules / Regole Obbligatorie PEFL v1.0

Before opening a Pull Request, every contribution **MUST** comply with the **Personal and Educational Free License (PEFL) v1.0** (`https://github.com/RubensRainelli/pefl-license-spec`):

1. **Source File Headers:** Every `.rs` file must keep the verbatim PEFL v1.0 copyright header at the top referencing **Rubens Rainelli**.
2. **Clause 3 Foreground Startup Check:** Never remove, weaken, or bypass the foreground EULA acceptance screen or its maximum 7-day local cache window.
3. **No Re-licensing:** Contributions are submitted under PEFL v1.0 (`LicenseRef-PEFL-1.0`). Do not introduce incompatible licensing headers or remove `LICENSE`, `LICENSE.it`, `NOTICE.md`, or `NOTICE_IT.md`.
4. **Bilingual Labels:** Any new user-facing text must be added to [`TextKey`](src/i18n.rs) in **both English and Italian**.

---

## 🛠️ Development Workflow / Flusso di Sviluppo

```bash
git clone https://github.com/RubensRainelli/simple-app-manager.git
cd simple-app-manager

# Verify formatting, build, lints, and unit tests:
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

### Pull Request Checklist / Lista di Controllo PR

- [ ] `cargo fmt --all -- --check` passes cleanly.
- [ ] `cargo clippy --all-targets -- -D warnings` passes with zero warnings.
- [ ] `cargo test --all-targets` passes completely.
- [ ] All new `.rs` files include the PEFL v1.0 header.
- [ ] All new UI/tray labels have both English and Italian translations in `src/i18n.rs`.
- [ ] Documentation (`README.md` / `docs/`) is updated if user behavior changed.
