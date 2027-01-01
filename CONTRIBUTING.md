# Contributing to DevClean

Read the [engineering guide](AGENTS.md), [security policy](SECURITY.md) and [roadmap](ROADMAP.md). Keep proposed changes narrow and include a reproducible case. Report security issues privately. Use temporary synthetic fixtures for filesystem tests and redact personal paths in issue reports.

## Local checks

Follow the [setup guide](README.md). Run these commands from the repository root.

```sh
pnpm exec prettier --check .
pnpm lint
pnpm typecheck
pnpm test
pnpm build
pnpm e2e
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --no-default-features --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo test --manifest-path src-tauri/Cargo.toml --locked --no-default-features
pnpm tauri build --debug --no-bundle
```

Playwright uses installed Chrome and the built production assets with mocked native commands. Rust tests use temporary fixtures. For native checks, isolate XDG data, config and cache directories and select only synthetic folders. Test both themes, keyboard navigation, reapproval and conflict messages. Keep lockfiles in sync. The [Linux workflow](.github/workflows/ci.yml) checks builds and tests without publishing.

## Scanner benchmark

Run `cargo run --manifest-path src-tauri/Cargo.toml --release --no-default-features --example scan_benchmark`. The fixture creates 1,000 temporary projects with 100 files each. Append `-- --mixed` for 100 projects with pnpm, Python and Rust layouts, symlinks and hard links. Both fixtures validate the totals against independent metadata sums and report scan, persistence, history, search, page sizes and cancellation after 5 ms. For resource data, measure the compiled example with a platform profiler. Report the filesystem, hardware, build profile and cache conditions.

## Ecosystem contributions

See [detection notes](docs/detection.md). Include both positive and negative examples. Keep restoration text informational. Never introduce executable rule content or cleanup commands.

## Pull requests

Discuss changes to scan scope or detection rules in an issue first. Keep each pull request focused and include the observed behavior, expected behavior, fixture and checks run. For interface changes, attach screenshots from synthetic projects. Follow the [code of conduct](CODE_OF_CONDUCT.md).

For packaging changes, follow the [Linux guide](packaging/README.md) and [manual verification checklist](docs/alpha-verification.md). Record the distribution, desktop, package version and whether you tested extraction or installation. The [tag workflow](.github/workflows/release.yml) builds unsigned candidates for review. Publication requires owner approval.
