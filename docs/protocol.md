# Field75 config protocol (recovered from Field Console v1.0.1, Ghidra 12.2 decompile)

Addresses refer to `Field Console Driver.exe` SHA-256 18e4d52d…919a (image base 0x400000).

## Transport
- HID collection usage page 0xFF1C / usage 0x92, interface 1, VID 0x05AC PID 0x024F
  (device table at 0x6d33c8). Report ID 0x04.
- Every request is a 64-byte output report; the app then reads a 64-byte input report
  (send+receive wrapper FUN_00477d20 -> overlapped WriteFile FUN_004b5e00).

## Request layout
| byte | meaning |
|------|---------|
| 0 | 0x04 report ID |
| 1–2 | checksum, little-endian: sum of bytes 3..63 (uint16) |
| 3 | command |
| 4 | payload length for this chunk |
| 5–6 | byte offset into the target block, little-endian |
| 7 | 0x00 (status in reply) |
| 8.. | payload (writes) |

Block transfers are chunked. Chunk size is set by FUN_0047ae40 (device +0x658):
0x38 (56) for connection mode 1/other, **0x18 (24) for mode 2**. Verified on hardware:
over the 2.4 GHz receiver 56-byte chunks return misaligned data; 24-byte chunks are correct.

## Reply layout
- byte 7 = status: 0xFF or 0xFE = error -> app aborts the loop.
- bytes 8.. = payload (reads).

## Commands (observed: function, direction)
| cmd | function | direction | notes |
|-----|----------|-----------|-------|
| 0x01 | FUN_00478950 | none | begin session; precedes every read/write batch |
| 0x02 | FUN_00478b60 | none | end session / commit; Sleep(10) first |
| 0x03 | FUN_00478f90 | read 0x22 bytes | device info block |
| 0x05 | FUN_0047a730 | read | lighting/profile settings |
| 0x06 | FUN_0047a4b0 | write | lighting/profile settings |
| 0x07 | FUN_00479a00 | read 510 B | **factory keymap** (dev+0x1cb8), slot lookup only |
| 0x09 | FUN_00479270 | write 510 B | **active keymap** — verified on hardware; no read-back exists |
| 0x0B | FUN_00479f50 | write | offset = param_3*param_4+… (indexed slots — macros?) |
| 0x15 | FUN_00479530 | write | |
| 0x17 | FUN_004797c0 | write | |
| 0x1A | FUN_0047a9c0 | read 6 B | status record (FUN_004861b0); byte 3 sent to UI as msg 0xd01 |
| 0x1B | FUN_00479ca0 | read 510 B | per-slot byte table (dev+0x1eb8), purpose TBD |
| 0x1C | FUN_00478d80 | none | |
| 0xAA | FUN_0047abb0 | none | receiver link-ready check (reply byte 8 = 0xFF) |

Startup sequence (FUN_00490290): 0x01, 0x03, 0x07, 0x1B, 0x02(1).
Semantics marked "likely" are inferences, not yet verified on hardware.

## Verified on hardware (2026-12-02, 2.4 GHz receiver)
- Replies echo bytes 3–6 of the request; byte 7 = 0x01 on success.
- 0x03 info (34 B): `aa 55 00 00 ff aa 18 00 02 00 … 0f 32 00 50 …`. Byte 5 (0xAA = 170) is the
  number of keymap slots; the app reads 170*3 = 510 bytes (FUN_0047ae10(info[5]*3)).
- 0x07 = **base keymap**, 170 slots × 3 bytes, **column-major, 6 rows per column**.
  Slot = `[type, modifier bits, HID usage]`:
  - type 0x20 = keyboard key (usage page 0x07); modifiers use the HID bit order
    (0x01 LCtrl, 0x02 LShift, 0x04 LAlt, 0x08 LGui, 0x10 RCtrl, 0x20 RShift, 0x40 RAlt, 0x80 RGui).
  - type 0x30 = consumer key, bytes 1–2 = usage little-endian (e.g. `30 e2 00` = Mute).
  - type 0xD0 `a2 0N` = device/BT-slot function N (inference); type 0xA0 = other Fn functions.
  - `20 00 00` = no key; `ff ff ff` = unused matrix position.
- 0x1B = 510 bytes, all zero on this board (likely Fn-layer overrides; inference).

## Receiver-mode handshake (0xAA) — verified
- In connection mode 2 (2.4 GHz receiver; same mode flag that selects 24-byte chunks), Field Console
  sends 0xAA before BEGIN, before the 0x09 write and before END, and aborts unless reply byte 8 == 0xFF.
- Observed reply: `04 aa 00 aa 00 00 00 00 ff …` (status byte 7 = 0x00, byte 8 = 0xFF = ready).

## Lighting (0x05 / 0x06)
Static field map (device struct dev+0x21c8, filled from UI struct dev+0x17e0 in FUN_004841f0):

| byte | UI src | evidence | meaning (inferred) |
|---|---|---|---|
| 0 | — | FUN_00486000 reads it alone at offset 0 | current profile |
| 1 | +0x17e0 | remapped through FUN_00417c50 table | effect / mode |
| 2 | +0x17e1 | indexes table 0x68101c | brightness |
| 3 | +0x17e2 | stored as `4 - x`; indexes timing table 0x6819b8, ×200 ms | speed |
| 5 | +0x17e4 | `== 0` selects a different colour path | multicolour flag |
| 6–7 | +0x17e5/6 | used together for colour | colour |

Observed (read-only, app's sequence AA,01,05@0×1,05@p*0x1e×0x1e,AA,02):
`00 01 02 02 00 00 00 99 ff 07 00 … 01 00 00 00 00 00 00 01 00 00` at offset 0.
Reads at 0x1e/0x3c/0x5a do **not** look like the same struct, and the write uses offset
`param_2 << 6` (64-byte stride) — per-profile layout still unresolved; no lighting writes yet.

### Earlier notes
- FUN_00486000: 0x05 read 1 byte at offset 0 = current profile; then 0x1E bytes at profile*0x1E.
- FUN_004862b0: 0x06 write 0x15 bytes at offset `profile << 6`, wrapped in 0x01 … 0x02.
- Brightness stored inverted (`4 - x`) at settings byte 3.

## Keymap write attempt (2026-12-02) — open question
- Sent AA, 01, 03, AA, 09 ×22 chunks (full 510-byte keymap with slot 3 = `20 00 29`), AA, 02.
  Every chunk acknowledged; 0x07, 0x1B and 0x03 all read back unchanged afterwards.
- App's save path (FUN_004a32e0) builds the 510-byte buffer from its UI key table; 0x09 sender
  FUN_00479270 only transmits when its second argument is 0 (meaning TBD).
- **Resolved (static + physical test):** the write worked — Caps Lock produced Esc on the keyboard.
  0x07 returns the *factory* layout, not the live map. FUN_004925a0 only uses it to find which matrix
  slot each of its 170 UI keys (table at 0x68cc70, `[type, mod, usage]` × 12-byte stride) occupies.
  Field Console never reads the active keymap back; it keeps its own profile files and rewrites the
  full 510 bytes with 0x09 on save. The CLI therefore stores the last written map locally
  (`~/.nuphy75/active-keymap.json`).
- 0x1B: per-slot byte table indexed by matrix slot (FUN_004925a0, with hard-coded overrides for
  slots 0x24, 0x60, 0x70–0x73). All zeros on the tested board. Purpose TBD.

## Remaining commands (static analysis, 2026-12-02)

### 0x0B — per-key RGB table write (FUN_00479f50, caller FUN_0049e580)
- Sent only when the lighting mode byte (UI +0x17e0 / dev +0x21c9... raw mode) is **0x15** (custom per-key).
- Payload: 510 bytes = `[R, G, B]` × 170, placed at `led_index * 3`, where `led_index` comes from the
  per-slot table built in FUN_004925a0 (0xFF = no LED). Colour taken from UI +0x17e5/6/7.
- Write offset = `param_3 * param_4 + chunk_offset` (profile × table size; exact params TBD).
- Confirms lighting settings bytes 6–8 = **R, G, B** (observed `00 99 ff`).
- No read command for this table was found.

### 0x15 — macro table write (FUN_00479530, callers FUN_00491470 / FUN_004a3c50)
Blob, written in chunks from offset 0:
| offset | size | field |
|---|---|---|
| 0 | u16 | magic 0x55AA (bytes `aa 55`) |
| 2 | u16 | total length (header + offsets + data) |
| 4 | u16 | macro count N |
| 6 | 10 | zero |
| 16 | u16 × N | offset of each macro from blob start |
| … | | macros |

Macro: `u16 event_count, u16 0`, then `event_count` × 4-byte events.
Event (FUN_00447d80, JSON "MacroInfo" fields): `[0..1] Delay ms (u16 LE)`,
`[2] Type | 0x80 if Action == "down"`, `[3] Button (key code)`.
Capacity check: `info[6] * 0x80` bytes (info[6] = 0x18 → 3072 B on the tested board).
Keys bound to macros use slot type `'p'` (0x70) or `'q'` (0x71) with byte 1 = macro index
(FUN_00490e80 / FUN_004a32e0; difference between p and q TBD, likely repeat mode).
No macro read command was found.

### 0x17 — "ShootData" upload (FUN_004797c0, caller FUN_004a4d10)
- Uploads DefaultData/ShootData_0..3.Shoot (the generic OEM "shoot key" gaming-macro feature, skin
  images AK47/M416/SCAR-L). Not relevant to keyboard configuration; not implemented.

### 0x1C — light state sync (FUN_00478d80, no payload)
- Sent to every device by FUN_0045ab30 when the global "control_light_status" toggle changes and on
  WM_POWERBROADCAST suspend (0x04) / resume (0x12), gated by dev+0x1898 != 0 and dev+0x1788 == 1.
- Likely "lights off/on" or "re-sync lighting" — candidate only; not tested.

### Status summary
| cmd | purpose | source | in CLI |
|---|---|---|---|
| 0x01/0x02 | begin/end | static + observed | yes |
| 0x03 | info | static + observed | yes |
| 0x05/0x06 | lighting settings | static + read observed | read only (probe) |
| 0x07 | factory keymap | static + observed | yes |
| 0x09 | keymap write | static + observed (physical) | yes |
| 0x0B | per-key RGB | static | no |
| 0x15 | macros | static | no |
| 0x17 | shoot-key data | static | no (out of scope) |
| 0x1A | 6-byte status | static | no |
| 0x1B | per-slot LED-index table | static + observed (zeros) | no |
| 0x1C | light state sync | static (candidate) | no |
| 0xAA | receiver link check | static + observed | yes |
