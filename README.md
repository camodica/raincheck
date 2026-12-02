# Raincheck

A small Windows app for the Wobkey Rainy75 Pro: remap keys on all four
layers, edit macros, keep a Fn cheat sheet handy, and save whole setups as
profiles. It talks to the keyboard's stock firmware over USB using the VIA
protocol. Nothing is written to the keyboard until you press **Write** and
confirm.

- Tech spec: https://claude.ai/artifact/1Cm7BPLRkfGNWVoca3npdx
- Design: https://claude.ai/artifact/18EkWZSa6WUBVJUNCVjeza

## Try it

- **Windows installer:** download `raincheck-windows-installer` from the
  latest green run of the CI workflow on `main` (Actions tab).
- **In a browser (demo mode, no keyboard):** `cd ui && trunk serve`, then
  open http://localhost:1420. The demo uses a simulated keyboard.

## Layout

| Path | What |
| --- | --- |
| `crates/core` | Shared model (keycodes, layout, keymap, macros, profiles, change queue). Native + wasm32. |
| `crates/proto` | VIA protocol codec, write flow, `MockKeyboard`. Pure Rust, native + wasm32. |
| `crates/device` | hidapi transport and I/O thread. |
| `src-tauri` | Tauri 2 app: commands, events, tray, overlay. |
| `ui` | Leptos (CSR) UI built with Trunk. `styles/tokens.css` holds the design tokens. |

## Develop

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk tauri-cli --locked

cd ui && trunk serve            # UI only, demo backend
cargo tauri dev                 # whole app (Windows)
cargo test -p raincheck-core -p raincheck-proto
```

See `CONTRIBUTING.md` for how the work is split.
