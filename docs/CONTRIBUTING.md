## Contributing and parallel work

We work feature-first with TDD (red → green → refactor). Each workstream must:
- Add tests first that fail (red).
- Implement the feature until tests pass (green).
- Refactor with tests staying green.

### Parallelization rules
- Each workstream owns a module directory and its tests.
- If you touch shared files (e.g., `src-tauri/src/lib.rs`, `Cargo.toml`, entitlements), coordinate via a small PR that lands first.
- Prefer adding new files over changing shared ones to reduce conflicts.
- Use feature flags and `#[cfg]` where applicable to isolate platform-specific code.

### Commands
- Run Rust tests: `cargo test -p localwhisper_lib -- --nocapture`
- Run macOS-only tests: `cargo test -p localwhisper_lib -- --ignored -- --nocapture`


