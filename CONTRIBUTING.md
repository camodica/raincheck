# Working in this repo

The v1 build is split into four workstreams that run in parallel (tech
spec, "Milestones and parallel workstreams"). Each owns its own files so
branches rarely conflict.

| Workstream | Owns |
| --- | --- |
| Scaffold (done) | `Cargo.toml`, `crates/core/src/{lib,api,layout,fingerprint}.rs`, `ui/src/{main,app,state,backend,tauri}.rs`, `ui/src/components/`, `ui/styles/{tokens,base,components,fonts}.css`, CI |
| A · Core model | `crates/core/src/{keycode,keymap,macros,profile,queue}.rs` |
| B · Protocol, device, backend | `crates/proto/`, `crates/device/`, `src-tauri/` |
| C · Keymap UI | `ui/src/screens/keymap.rs`, `ui/src/demo.rs` |
| D · Other screens | `ui/src/screens/` except `keymap.rs` |

Rules:

- Change a file you don't own only when you must, keep the change small,
  and say why in the PR description. Shared types in `crates/core/src/api.rs`
  are a contract: add, don't rename.
- Screen CSS goes in `ui/styles/screens.css` under a `/* --- <screen> --- */`
  heading for your screen. Use the variables in `tokens.css`, never raw
  colors.
- Before pushing: `cargo fmt --all`, `cargo test -p raincheck-core -p raincheck-proto`,
  `cargo clippy --workspace --exclude raincheck-ui --all-targets -- -D warnings`,
  `cargo clippy -p raincheck-ui --target wasm32-unknown-unknown -- -D warnings`,
  and `cd ui && trunk build`.
- Check screens against the design canvas with a screenshot in demo mode.
- Never send a write, reset or bootloader command to real hardware from a
  test. Only `MockKeyboard`.
