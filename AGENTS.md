# DevClean engineering guide

DevClean is a local-first Linux developer storage analyzer. Read ROADMAP.md, SECURITY.md and the architecture records before changing scan scope or permissions. The desktop is read-only. Preserve user changes and keep all tests isolated in temporary fixtures. Never run a scan on startup, execute cleanup on user content, request elevation, upload paths, or publish without authorization.

- The Rust library owns scope, detection, accounting and persistence. Tauri commands expose only the operations needed by the UI. Keep the core buildable with `--no-default-features`.
- Keep native selection as the authority for roots. Bind approval to device, inode, mount and grant generation. Require renewed approval for missing or mismatched grants. Treat renderer inputs as untrusted. Never trust a path from a rendered row for a filesystem operation.
- Keep path and estimate decisions in `src-tauri/src/policy.rs`. Preserve separate evidence for symlinks, hard links, sensitive entries, exclusions and partial scans. Respect nested ownership and count each artifact once.
- Keep session commands scoped to the backend session ID. Preserve the saving boundary, terminal events and status recovery. Update Rust, TypeScript and IPC fixtures together.
- Keep tree requests paginated and query keys scoped to snapshot IDs. Evict pruned snapshots. Preserve the transactional migration path from v1 and v2 databases.
- Keep cleanup requests limited to scan and candidate IDs. Resolve them in Rust against the retained snapshot and current policy. Preserve descriptor-relative verification, the subtree fingerprint, validation limits and immutable plan records. Restoration strings are display text only.
- Use generation-checked, scoped configuration mutations in immediate SQLite transactions. Update policy revision with scope or protection changes. Check retention, revision and expiry at publication, inspection and cancellation. Record contradictory observations before publishing progress.
- Apply the configured root-relative depth to both discovery and validation. Preserve project marker evidence, application-state exclusions and separate observed, eligible and validated totals.
- Use project-local pnpm and Cargo caches when appropriate. No global installs or system configuration changes. Keep both lockfiles.
- Run `pnpm lint`, `pnpm test`, `pnpm build`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` from the appropriate directories. Run desktop smoke tests with isolated XDG data.
- Phase 2A.2 prepares the read-only Linux alpha. Use the [release report](docs/alpha-release-report.md) to distinguish package extraction, startup and installation. Keep generated executables out of Git. Publication requires explicit owner approval.
- Phase 2B permits moves and restoration only inside the Rust unit-test harness. Keep the executor and recovery backend under `cfg(test)`. The harness must create its own temporary workspace, quarantine and database. Reject external paths and keep production IPC limited to previews and history.
- Preserve the v5 journal independently of scan retention. Commit the intention before moving, verify the outcome and never replay uncertain work. Production execution requires a separate safety review and explicit owner approval. See the [Phase 2B report](docs/phase-2b-report.md).
- Update docs and the roadmap for each phase. Document limitations and measured results.
