# Arena Returns Launcher

Tauri 2 desktop launcher for Windows x64, Linux x86-64 and universal macOS. The Svelte UI lives in `src/`. Rust handles game installation, Java startup and launcher updates in `src-tauri/src/`.

## Development

Install Node.js 24, [rustup](https://rustup.rs/) and the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/). Development, CI and the AppImage build use `rust-toolchain.toml`.

```sh
npm ci
npm run tauri dev
```

Local builds use the existing game directory and can update the game. Launcher self-updates are enabled only in signed deployment builds.

## Checks and packaging

```sh
npm test
npm run build
cd src-tauri
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Run local builds from the repository root after `npm ci`.

| Production | Beta | Host and output |
| --- | --- | --- |
| `npm run build:windows` | `npm run build:beta:windows` | Windows x64 builds an NSIS installer. Linux with MinGW-w64 and bsdtar builds a portable ZIP in `dist-windows/`. |
| `npm run build:mac` | `npm run build:beta:mac` | macOS with Xcode builds a universal app and DMG. |
| `npm run build:linux` | `npm run build:beta:linux` | Docker builds an Ubuntu 22.04 x86-64 AppImage in `dist-linux/`. |

Native Windows and macOS packages are under `src-tauri/target/release/bundle/` and `src-tauri/target/universal-apple-darwin/release/bundle/` respectively.

[CI](.github/workflows/ci.yml) runs on pushes and pull requests targeting `master`. It tests and builds the Windows NSIS installer, Linux AppImage and universal macOS app and DMG. It publishes nothing. macOS uses ad hoc signing without notarization.

## Deploy

### Bump the version

Set the same `X.Y.Z` version in `package.json` and the `[package]` section of `src-tauri/Cargo.toml`. Refresh both lockfiles from the repository root.

```sh
npm install --package-lock-only
cargo check --manifest-path src-tauri/Cargo.toml
```

Commit and push all four files. The deployment workflow creates the Git tag.

### Publish

Open **Actions → Deploy → Run workflow**, select the ref and choose a channel. To promote a tested beta, run **production** on the same commit without another version bump.

| Channel | GitHub release | Update feed on `launcher.cdn.arenareturns.com` |
| --- | --- | --- |
| `beta` | `vX.Y.Z-beta` (prerelease) | `/launcher/beta/latest.json` |
| `production` | `vX.Y.Z` | `/launcher/latest.json` |

`Arena Returns Launcher Beta` installs alongside production. Each edition has its own update feed, settings and launcher logs. Both use the same `ArenaReturnsClient` directory and lock it during updates, verification and launch.

Versions must increase within each channel. [Deploy](.github/workflows/deploy.yml) checks existing tags, releases and the selected feed before building. It waits for all three platforms, verifies updater signatures and signed versions, uploads the packages and checks their SHA-256 through the CDN. It then switches the feed and publishes the GitHub release for the selected commit.

If publication stops with a draft, check the origin's `latest.json` before retrying. If it already matches the draft, publish that draft. Otherwise resolve the failed upload and remove the unpublished draft before retrying.

## GitHub Actions configuration

- **Repository** — Set `TAURI_SIGNING_PUBLIC_KEY` as a variable and `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` as secrets. Use the [Tauri updater key](https://v2.tauri.app/plugin/updater/) file contents.
- **Optional Windows signing** — Set `WINDOWS_CERTIFICATE_THUMBPRINT` as a variable and `WINDOWS_CERTIFICATE` (base64 PFX) and `WINDOWS_CERTIFICATE_PASSWORD` as secrets.
- **Environments** — Configure `launcher-beta` and `launcher-production` with variables `S3_ENDPOINT` (HTTPS), `S3_BUCKET`, optional `S3_REGION` (defaults to `auto`) and secrets `S3_ACCESS_KEY`, `S3_SECRET_KEY`. Grant access to read the feed and upload packages and conditional feed updates under the channel prefix.
- **CDN** — Serve versioned packages unchanged. Revalidate each `latest.json` and disable caching of missing feeds.
