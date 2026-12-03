Read-only probe output from Corbin's Rainy75 Pro (wired, 2026-12-01; a
second read on 2026-12-03 was byte-identical):

- `keymap.bin`: the 0x12 dynamic keymap, 4 layers x 128 big-endian keycodes.
  `MockKeyboard` and the layout tests load it.
- `macro.bin`: the 0x0E macro buffer (512 bytes, all zero: no macros).
- `probe-output.txt`: every request and reply, with the decoded handshake.
