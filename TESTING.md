# Testing Raincheck

## Automated (no hardware)

```sh
cargo test -p raincheck-core -p raincheck-proto -p raincheck-device
cargo clippy --workspace --exclude raincheck-ui --all-targets -- -D warnings
cargo clippy -p raincheck-ui --target wasm32-unknown-unknown -- -D warnings
cd ui && trunk build
```

## Demo mode (browser, no keyboard)

`cd ui && trunk serve`, then open:

| URL | What it shows |
| --- | --- |
| `http://localhost:1420/?demo` | Normal demo. Caps Lock → Esc is queued. Write it to see the full flow. |
| `?demo&fault=verify` | Key writes don't stick: the change stays queued and an alert explains. |
| `?demo&fault=unplug` | The cable is pulled after the first key lands. Queue 2+ changes to see a partial write. |
| `?demo&fault=timeout` | The keyboard stops answering for a few requests. |
| `?overlay` | The Fn overlay window's page. |

## On the real keyboard (Windows, wired)

Do these in order. Stop at the first surprise and save diagnostics
(Settings → Save diagnostics to a file).

Before you start:

- Install from the `raincheck-windows-installer` artifact on the latest
  green CI run on `main`.
- Close usevia.app and Wobkey's web driver, since they share the same
  USB channel.
- Plug in the cable and press Fn + Tab for wired mode.

1. **Connect.** The header says "Rainy75 Pro · Wired". In Settings,
   protocol is VIA v3 (11), 4 layers, 16 · 512 bytes.
2. **Keymap matches the board.** Base layer: every key shows its own
   legend, and nothing shows as "?" or "M0". Fn layer: arrows show
   Bright +/−, Slower and Faster. If any key looks wrong, Save diagnostics:
   the file lists "calibration moved" and "unmatched" keys.
3. **First write.** Remap Caps Lock → Esc, then Write 1 change, keeping
   the backup ticked. In Notepad, Caps Lock now acts as Esc. A backup
   appears in `Documents\Raincheck\Backups`.
4. **It survives a replug.** Unplug the cable, wait 5 s and plug it back
   in. Caps Lock is still Esc and Raincheck still shows it.
5. **Undo it.** Change Caps back to Caps Lock and write. Caps Lock works
   again.
6. **Partial write.** Queue 3 key changes. Click Write and pull the
   cable within a second. Plug it back in. Every change that reached the
   board is gone from the list, and the rest are still queued. Write
   again to finish.
7. **Macro.** Create a macro (Ctrl+Shift+Esc), put it on a spare key
   (for example F13 or a Layer 3 key), write, and press it. Task Manager
   opens.
8. **Profiles.** Save the current setup as "Test", load "Wobkey
   default", write, then load "Test" and write. Export "Test" and import
   the file back.
9. **Timing.** In Settings, turn on Detailed logging, write one change,
   and save diagnostics. Each write should answer well under 500 ms.
10. **Lighting reads.** The Lighting screen shows effect, brightness,
    speed and color. Cycle effects with Fn + Enter and press Read again:
    the numbers change. If the backlight never shows a color, it's white
    only. Tell Claude so the color controls can be removed.
11. **Lighting keys (experimental).** Only after 1 to 10 pass. Add
    lighting keys with "Number row" first, not F5–F12, then write and try
    Fn + 1 to 8. Fn + F5–F12 hold Wobkey's own functions; overwriting
    them may lose those functions for good.
12. **2.4 GHz dongle.** Unplug the cable and use the dongle. The header
    should say "2.4 GHz · limited" and the app should be read-only.
    Record whether the keymap loads.
13. **Fn overlay.** Press Ctrl+Alt+/. A keyboard with the Fn actions
    appears near the bottom of the screen, and clicks pass through it.
    Press Ctrl+Alt+/ again to hide it.
