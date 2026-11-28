# Forking, Customizing & Contributing

Agenda is published under the **[MIT License](LICENSE-MIT)**: you are free to fork it, customize it, translate it, or distribute your own builds without restriction.

---

## 1. Fork and Publish Your Own Releases (Linux, macOS, Android, CLI)

The repository ships with a complete GitHub Actions CI pipeline ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)) that works out of the box on any fork:

1. Click **Fork** on GitHub.
2. Enable GitHub Actions on your fork (**Actions** tab).
3. *(Recommended if you distribute your own Android APK)*:
   - Change `"identifier": "dev.localfirst.agenda"` in [`app/src-tauri/tauri.conf.json`](app/src-tauri/tauri.conf.json) if you want your fork installed side-by-side with the upstream app.
   - Generate a persistent signing keystore and add 3 repository secrets under *Settings → Secrets and variables → Actions*:
     - `ANDROID_KEYSTORE_B64` (base64-encoded `.jks` keystore)
     - `ANDROID_KEYSTORE_PASSWORD`
     - `ANDROID_KEY_ALIAS`
   - Without these secrets, CI still signs the APK with an ephemeral key (works fine, but requires uninstalling before upgrading).
4. To publish a full Release on your fork:
   - Align the version in `Cargo.toml`, `Cargo.lock`, `app/src-tauri/Cargo.toml`, `app/src-tauri/Cargo.lock`, `app/src-tauri/tauri.conf.json`, `packaging/arch/PKGBUILD`, and `packaging/arch-bin/PKGBUILD`.
   - Push a `vX.Y.Z` tag (or a commit containing `[release]`), or trigger the **CI** workflow manually on that tag.

---

## 2. Where to Edit What

| Goal | Relevant Files |
|---|---|
| Colors, typography, light/dark themes | [`ui/app.css`](ui/app.css), [`ui/js/theme.js`](ui/js/theme.js) |
| Calendar & task views (Agenda, Week, Month, Tasks) | [`ui/js/views/`](ui/js/views/) |
| Natural language parsing (EN + FR or add a language) | [`crates/agenda-core/src/nlp.rs`](crates/agenda-core/src/nlp.rs) |
| Add a field or evolve the Markdown schema | [`crates/agenda-core/src/model.rs`](crates/agenda-core/src/model.rs), [`docs/AGENDA.md`](docs/AGENDA.md) |
| Add an API method, CLI flag, or MCP tool | [`crates/agenda-core/src/api/`](crates/agenda-core/src/api/), [`crates/agenda-cli/src/`](crates/agenda-cli/src/) |
| Android integration (permissions, JS bridge) | [`app/android-patch.sh`](app/android-patch.sh) |
| Autonomous installer & agent playbook | [`install.sh`](install.sh), [`llms.txt`](llms.txt) |

---

## 3. Local Development & Verification

### Prerequisites
- Stable Rust (`rustup`) with `clippy` and `rustfmt`
- Node.js 22+ (for Tauri and Playwright E2E)
- On Linux (for desktop builds): `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `libayatana-appindicator3-dev`

### Verification Commands

```sh
# 1. Zero external dependencies in core & CLI (enforced in CI)
cargo tree -p agenda-core --edges normal,build --prefix none
cargo tree -p agenda-cli --edges normal,build --prefix none

# 2. Formatting, lints, and unit tests
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Benchmarks (6,000 files) & memory footprint
GARDER=1 cargo run --release -p agenda-core --example bench
cargo run --release -p agenda-core --example memtest /tmp/agenda-bench-<pid>

# 4. Playwright UI E2E tests
cargo build --release -p agenda-cli
cd e2e && npm ci && npx playwright install chromium && npx playwright test
```

---

## 4. Pull Request Guidelines

- **Zero external dependencies in `agenda-core` and `agenda-cli`** (enforced automatically by CI). External crates stay confined to `app/src-tauri`.
- **Zero data loss**: unknown YAML fields stay preserved byte-for-byte, writes are atomic, and deletions go through `.trash/`.
- **Backward compatibility of `AGENDA.md`**: folders created by earlier versions must always open cleanly without destructive migrations.
- **Performance changes**: measure before/after with `bench` and `memtest` on the same machine.
