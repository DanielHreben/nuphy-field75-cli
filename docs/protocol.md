# Field75 config protocol (recovered from Field Console v1.0.1, Ghidra 12.2 decompile; re-verified in REA with Ghidra 12.1.4)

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

### Lighting, redone in REA (Ghidra 12.1.4)
- [observation] FUN_00486000 (`ev_f2e96717…`): 0x05 read 1 byte @0 → profile p; then 0x05 read
  0x1E bytes @ `p*0x1E` into +0x21c8. Byte 0 of the record is then overwritten with p. Byte 1 (mode)
  is mapped firmware→UI index through the table at FUN_00417c50. Byte 3 (speed) is stored as `4 - x`.
- [observation] FUN_004862b0 (`ev_b7fc8e02…`, reached only through vtable 0x69397c, `ev_0709debe…`):
  maps the mode back UI→firmware, flips speed back (`4 - x`), optional BEGIN, then
  **0x06 write 0x15 bytes @ `param_1 << 6`**, then END.
- [observation] FUN_004841f0 (`ev_4499d380…`) loads the 15-byte default record from FUN_00443730 into
  +0x17e0, then copies 17e0→21c9 (mode), 17e1→21ca (brightness), 17e2→21cb (speed), 17e4..17e7→21cd..21d0
  (multicolour flag, R, G, B). This is a "load defaults" path; it sends nothing.
- [observation] The 0x06 builder FUN_0047a4b0 has 5 call sites (`ev_cc7aacac…`) with **three layouts**:
  | caller | struct | length | offset | evidence |
  |---|---|---|---|---|
  | FUN_004920f0 | +0x2350 | 0x1E | `p*0x1E` | `ev_7c9f7149…` |
  | FUN_004862b0 / FUN_004ae940 | +0x21c8 / +0x2170 | 0x15 | `p << 6` | `ev_b7fc8e02…`, `ev_cc62cf30…` |
  | FUN_004a5a70 (×2) | — | 0x42 | `p << 7` | `ev_30b5b1a7…` |
- [inference] The driver serves several keyboard models; each device class has its own lighting layout.
  Only the `p*0x1E`/0x1E variant matches the 0x05 read path, but the read path's own class
  (+0x21c8) writes with `p << 6`.
- ~~[unknown] Which variant Field75 uses~~ → **resolved** (see next section). The REA unknowns
  `unk_45511885…` / `unk_47acf25c…` are still `open` in REA: `update_unknown` failed with
  `evidence_integrity_mismatch`, and this client can't send a null `resolution`. The resolution
  is recorded here instead.

### Lighting: which device class Field75 uses — resolved (2026-12-02)
- [observation] FUN_00402100 (`ev_103df96a…`) builds the device list. Entry 1 is `"keyboard"`,
  VID 0x5AC, PID 0x24F, which is this receiver. The other entries are mouse 0x320F:0x221C,
  MousePad 0x320F:0x1004 and HD 0xC76:0x1630.
- [observation] FUN_0045c240 (`ev_4f759dce…`) returns that entry's index. FUN_0045d680 (`ev_6b14888f…`)
  uses the same index into FUN_004023f0's table (`ev_9408434a…`), whose entry 1 is
  `XML\DeviceXml\keyboarddevice.xml`. That file contains `<EevisionKeyboardDevice`.
- [observation] The DuiLib factory FUN_00451340 (`ev_aa4f9eae…`) maps `EevisionKeyboardDevice` to
  constructor FUN_0048dcd0, which uses vtable 0x693a1c. RTTI names the class
  `.?AVCEevisionKeyboardDevice@@`. The other vtables are `CEevisionHS6533Device` (0x6936e8),
  `CEevisionMouseDevice` (0x693e10) and `CEevisionMousePadDevice` (0x694144). Vtable slot 165 is
  the lighting write in all four classes.
- [observation] Keyboard read FUN_00490440 (`ev_be82cc6e…`): 0x05 reads 1 byte @0 → p, then
  0x1E bytes @ `p*0x1E` into +0x2350. Keyboard write FUN_004920f0 (`ev_7c9f7149…`, slot 165 per
  `ev_3b16406e…`): copies the 30 bytes at +0x2350, overrides the UI fields, sets byte 0 = p, then
  sends 0x06 with 0x1E bytes @ `p*0x1E`. The `<<6` and `<<7` writers belong to the other classes.
- **Record layout (30 bytes, keyboard class):**
  | byte | meaning | tag |
  |---|---|---|
  | 0 | profile number | observation |
  | 1 | effect, firmware value (list = default_light.json array 0; 0x15 = custom/per-key) | observation (list mapping: inference) |
  | 2 | brightness | observation (range 0..4: inference) |
  | 3 | speed, stored `4 - x` | observation |
  | 4 | UI +0x17e3 (unknown) | observation |
  | 5 | multicolour flag | observation |
  | 6–8 | R, G, B | observation |
  | 0x12, 0x13–0x15, 0x19, 0x1b | other UI fields (unknown) | observation |
  If the firmware effect is 0x1D/0x1E (audio/capture, driven by the host app), the write sends
  0xFE in byte 1 instead.
- [observation, hardware, read-only] `nuphy75 light --raw` gives profile 0:
  `00 01 02 02 00 00 00 99 ff 07 … 01 … 01 00 00` = static, brightness 2, speed 2, #0099ff.
  #0099ff is one of the colours in Field Console's palette (`color_option_info.config`).
- CLI: `nuphy75 light [--mode M] [--brightness B] [--speed S] [--color RRGGBB] [--dry-run]`
  reads the current record, changes only those fields, and writes the full 30 bytes back
  (0xAA, then 0x06 in 24-byte chunks). Before writing it saves the old record to
  `~/.nuphy75/backups/light-p<profile>-<ts>.hex`.
- [observation, hardware] 2026-12-02: first lighting write, `light --color ff0000`. Every chunk was
  acknowledged, and 0x05 now reads back `00 01 02 02 00 00 ff 00 00 07 …`: only bytes 6–8 changed.
  So 0x06 does persist, unlike 0x09 vs 0x07. **The user confirmed the LEDs turned red: lighting write verified.**
  Previous record: `~/.nuphy75/backups/light-p0-1796214405.hex`.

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

### 0x0B per-key RGB, redone in REA (2026-12-02)
- [observation] Full send is FUN_0049e870 (`ev_90ac5b88…`); the single-key update is FUN_0049e580
  (`ev_f2fdeb8a…`, keyboard vtable slot 237). Both send only when the effect is 0x15 (custom).
  Both build a zeroed 512-byte buffer and, for each UI key k, put `[R,G,B]` at `led[k]*3`. The full
  send scales each channel by the key's alpha (`c*a >> 8`). They then call
  `FUN_00479f50(buf, slots*3 = 510, page = UI +0x17ec, 0x200)`, which writes at `page*0x200 + chunk_off`.
  UI +0x17ec is lighting-record byte 0x19 (0 on this board). [evidence: assembly at 0x49ea7f / 0x49e81c]
- [observation] `led[k]` comes from FUN_004925a0 (`ev_0f55b94c…`). Key k's matrix slot is the slot
  whose factory-keymap triple (0x07, dev+0x1cb8) equals UI key table 0x68cc70[k]. Then
  `led[k] = dev+0x1eb8[slot]`, and dev+0x1eb8 is the **0x1B** read (decomp FUN_00479ca0 caller,
  dev+0x1cb8 ← 0x07 / dev+0x1eb8 ← 0x1B). The code hard-codes six UI keys:
  0x24→0x5b, 0x60→0x58, 0x70→0x4d, 0x71→0x53, 0x72→0x59, 0x73→0x5f.
- [observation] 0x1B length is `keymap_len / 3` = 170 bytes (one per slot), not 510. CLI fixed.
- [observation, hardware, read-only] Over the 2.4 GHz receiver, 0x1B answers every chunk with status
  0x01 and **all-zero payload** (raw replies dumped 2026-12-02). With that data Field Console itself
  would place every key on LED 0. So the LED map is not available over the receiver.
- [unknown] Whether 0x1B returns real data over a USB cable (the receiver may not relay it), or
  whether this firmware leaves it empty. No other LED map exists in the shipped files
  (keyboarddevice.xml only has UI key buttons).
- [observation, hardware, read-only] **Over the USB cable 0x1B returns the real table**:
  an identity map (LED index = slot index) for the 125 slots below 125 that hold a physical key,
  0xFF for slots without one, and zeros from slot 125 on. Saved as
  `tests/fixtures/led-table-2026-12-02.hex`. The receiver does not relay it.
- [observation, hardware] Wired-mode replies differ: 0xAA answers byte 8 = 0x00 (not 0xFF), and
  BEGIN/END answer status 0xFF. The CLI picks the interface whose keyboard answers (0xAA → 0xFF
  means receiver; otherwise an info read with the aa55 header means cable) and skips 0xAA when wired.
- [observation, hardware] 2026-12-02, over the cable: `rgb --clear --all 000000 Esc=ff0000
  W=00ff00` sent the 510-byte 0x0B table at page 0 and set the effect to 0x15. **The user confirmed
  only Esc lit red and W green, everything else dark: per-key write verified.**
- CLI: `nuphy75 rgb` uses 0x1B when it is non-zero, caches it in `~/.nuphy75/led-table.hex`, and
  otherwise falls back to the cache or the built-in table.
- [observation, hardware] 2026-12-02, through the receiver: the same kind of 0x0B write (Esc blue,
  Space magenta) was acknowledged chunk by chunk, but **the LEDs did not change** (the user confirmed).
- [observation] This matches the code. +0xec8 is Field Console's connection-mode flag: toggling it to 0
  calls FUN_0047ae40(1), cable mode with 0x38 chunks. The single-key update FUN_0049e580 sends 0x0B
  only when +0xec8 == 0, so the app never sends per-key colours over the receiver.
  **Per-key RGB is cable-only.** The CLI refuses `rgb` writes over the receiver.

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
Header bytes 2–3 of each macro are left uninitialised by Field Console (FUN_00605e90 buffer);
nuphy75 writes 0. The total is `0x10 + N*6 + Σ events*4` (FUN_00491470: `N*6`, then `+= events*4`).
Session: BEGIN (FUN_00478950), 0xAA if wireless, chunks, END (FUN_00478b60), all inside
FUN_00491470, gated only on the device-open flag (FUN_00430940 = `+0x14`), not on cable mode.
Each chunk is accepted unless reply byte 7 is 0xFE/0xFF (FUN_00479530) — observation.

**Event type / button** (observation: recorder lookup tables, 6-byte rows `[VK u16, 0x20, mod, usage, 0]`):
| type | button | table |
|---|---|---|
| 0x09 | HID modifier bit (LCtrl 01, LShift 02, LAlt 04, LGui 08, RCtrl 10 … RGui 80) | 0x6c4ea0 rows 0–7, byte +3 |
| 0x0A | HID keyboard usage (A = 04, 1 = 1E, Enter = 28) | 0x6c4ea0 rows 8+, byte +4 |
| 0x01 | mouse button bit (left 01, right 02, middle 04, back 08, forward 10) | 0x6c4e40, byte +3 |
Rows checked: VK 0xA2 (LCtrl) → `a2 00 20 01 00 00`, VK 0x41 (A) → `41 00 20 00 04 00`.
Whether the delay is applied before or after its event: unknown (nuphy75 treats it as "after").

**Macro keys — resolved (2026-12-03, observation).** FUN_00410720 case 9 builds the slot from the
key-settings UI, FUN_00411320 decodes it, FUN_00490e80 copies in-memory `+2,+3,+4` to the wire:
| slot | meaning |
|---|---|
| `70 i m` | play macro i; m = index in the "release" combo: 0 Regular, 1 Release Stop, 2 Press Down, 3 Release Immediately |
| `71 i n` | play macro i, "Stop after the specified number of times", n = 1..255 (`keyset_macro_cycle_edit`) |
What the firmware does in modes 0–3 is known only from those labels (inference).
FUN_00490e80 renumbers macro indices to their position in the table being written and resets
keys whose macro is gone to their factory slot (`+6..+10`).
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
| 0x15 | macros | static + verified over cable (2026-12-03); not applied over receiver | yes (cable only) |
| 0x17 | shoot-key data | static | no (out of scope) |
| 0x1A | 6-byte status | static | no |
| 0x1B | per-slot LED-index table | static + observed (zeros) | no |
| 0x1C | light state sync | static (candidate) | no |
| 0xAA | receiver link check | static + observed | yes |

## REA evidence ledger (Ghidra 12.1.4, binary sha256 18e4d52d…919a)
Tags: **observation** = read directly from the decompile (REA confidence `observed`, authority
`shipped-artifact`) or seen on hardware; **inference** = our reading of it; **unknown** = REA residual unknown.

| cmd | builder | evidence id | tag | hardware |
|---|---|---|---|---|
| 0x01 begin | FUN_00478950 | ev_6f901c22fa65c8f342301a4753e025f752098403ddf74ba7986879fbb4d1a05c | observation | observed |
| 0x02 end | FUN_00478b60 | ev_3611aa3093d6b40f9cc8fd8a831b00e2ed0d38a04f27615f16bca75a57dda5c4 | observation | observed |
| 0x03 info | FUN_00478f90 | ev_143119ade43d4cb4567d92c4348cf450303522300ece2f8c2f4bdae064d72211 | observation | observed (34 B, info[5]=0xAA) |
| 0x05 light read | FUN_0047a730 | ev_09bfc375d1b7a20e8339aa643666a1814bcdd0ad9cc1f0f86f28af4ade0108ce | observation | observed (profile-0 record) |
| 0x06 light write | FUN_0047a4b0 | ev_5f67e334b870b5a99940b2ddbdc49a4d9e90d7e90861a7986fba9ccae49d0011 | observation | not sent |
| 0x07 factory keymap | FUN_00479a00 | ev_1203e405453ce793b4419f73e4b711f8aae99ba64c113d1e95c4f41081869836 | observation | observed (510 B) |
| 0x09 keymap write | FUN_00479270 | ev_af8e3a5548ae657221e40d6e1b1d6084a3a74acdf7c41eb69de342c3fb198891 | observation | verified (Caps→Esc) |
| 0x0B per-key RGB | FUN_00479f50 | ev_3acf3fca5f331eaeaf0a9def56e364fee976f013b604b08044111e5f1840a59f | observation | not sent |
| 0x15 macro write | FUN_00479530 | ev_64ad710ee9dbe7ace5aff4072142fae2c08200ac8c17ad70bcfd5b4d777d404a | observation | not sent |
| 0x17 ShootData | FUN_004797c0 | ev_be906f7954d0083846c8caba930a20c1c736eea81378d1f308fb7f02a7496e65 | observation | out of scope |
| 0x1A status | FUN_0047a9c0 | ev_6c2b84c26541528d1dd4b41ea692fa7a70737fb4f57916eb3f35fca028231e73 | observation | — |
| 0x1B slot table | FUN_00479ca0 | ev_f7431a5c7cc4a9a4d67f0eabd5d066844dc5ecdf13cf519432b5980d7b7616dd | observation | observed (all zero) |
| 0x1C light sync | FUN_00478d80 | ev_1d6d821ec99bfca3b6f6ed2ac59800d7d0f4ae1a6dc971b036ffd69ffe6c5a1a | observation (meaning: inference) | not sent |
| 0xAA link ready | FUN_0047abb0 | ev_17f4c06f010137261440a0d8ba6ffc3bd895c9817e9187487830b973800c5e85 | observation | observed (byte 8 = 0xFF) |

Supporting functions:
- Transfer loop FUN_00477d20: `ev_18bf270c8dbc17577340d275ec494798fa72076c92303681f3479219cb4b77ff`. Pads the report to 0x40 bytes; the timeout is 1000 ms, or 5000 ms when +0x64c is set (receiver mode).
- Chunk-size switch FUN_0047ae40: `ev_3b54e40b78b9a36600438e32ebc9cb7de620ddc8c615ccac4e6e30cc1a1618dc`. Mode 2 sets +0x64c=1 and chunk 0x18; other modes use 0x38. [observation] The 24-byte chunk was confirmed on hardware.
- Slot lookup FUN_004925a0: `ev_0f55b94c3339d1a35a472f080f8ec6b20d3bd65f3bb7bb6e545aad3f108c2d7c`.

### Open unknowns (REA `record_unknown`)
| id | domain | question |
|---|---|---|
| unk_47acf25c07bf2a21fd259d382c98c4c8628c950cf24593579f63fa21410ef356 | lighting | per-profile offset — **resolved in docs**: `p*0x1E` for both read and write in the keyboard class |
| unk_455118858605e9ea4adc728bca43f09c65de0a58288e283272ede834882febb7 | lighting | which 0x06 layout is Field75's — **resolved in docs** (keyboard class, 0x1E @ p*0x1E); REA status not updated |
| unk_d1552a31f96131c157da8a90b2845e5949fa4c6f578c2c566c1c020e86b9b330 | macro | 'p' (0x70) vs 'q' (0x71) — **resolved in docs** (release mode vs repeat count) |
| unk_f143ffa7b90725668bae15211294dfde4d6ac11babd9a998319885fb5121d90b | command | meaning of 0x1C |
| unk_fbe5e8ef27765d2ad282afde07a4eb60b7baf505a1f720a5087d0b0166ca96a7 | command | purpose of the 0x1B per-slot table |
| unk_96221392234406aad2692d0c03a17c6f354badfb5e5f70943ad4d98d4260be05 | keymap | 0x09 `param_2 == 0` guard |
| unk_9128844fb70a6b52042131dec3faa995c098985e53e7a86d660ccaa89f0ea92b | command | meaning of the 6-byte 0x1A status |

## Macro write over the receiver — hardware log (2026-12-03)
Link: 2.4 GHz receiver (cable not plugged in; the receiver enumerates as "USB Receiver" plus "NuPhy Field75").
- `macro set hello "down:LShift H up:LShift I"`: 46-byte table, every 0x15 chunk acknowledged.
- `macro bind Home hello`: keymap written with Home = `70 00 00`.
- Pressing Home played the macro **already on the keyboard at index 0** (the user's Field Console
  macro: Spotlight, then types "finder"), not "Hi". Observation: the keymap write applied, the
  macro table write did not. Inference: like 0x0B and 0x1B, the receiver does not pass 0x15 on,
  although Field Console's code sends it in both modes. Unverified over the cable.
- Side effect: the keymap write was built from the factory map + nuphy75's state, so the user's
  Field Console macro-key bindings were reset to factory. The macro definitions appear to be
  still on the keyboard (index 0 plays). nuphy75 now needs `--force` for a first keymap or
  macro-table write, refuses 0x15 over the receiver, and has `macro bind KEY --index N` /
  `macro unbind KEY` for rebinding macros it did not write.

### Rebuild of the user's macro keys (2026-12-03) — verified
Through the receiver, keymap writes only (`macro bind KEY --index N`). Binding a known key to
index N and pressing it identified the user's Field Console macros: 0 Finder, 1 Firefox,
2 VS Code, 3 iTerm, 4 Claude, 5 Codex, 6 Opencode. Then G1–G7 were bound, assuming G-key N's
factory slot is `d0 a2 0N`: slots #97–#100 (col 16, rows 1–4) = G1–G4, #29/#35/#47 (row 5) =
G5–G7, #53 = `d0 a2 08` = G8 (verified 2026-12-03: bound to a Safari macro, the user confirmed it works). **The user confirmed every G key
opens the right app**, so `d0 a2 0N` = GN is verified for N = 1..8; `keymap` now shows these as G1–G8.

### 0x15 over the USB cable — verified (2026-12-03)
`macro push` wrote 7 macros (666 bytes, 24-byte chunks, one BEGIN…END) over the cable; every
chunk was acknowledged. The VS Code macro was changed to type "visual studio code" so the new
table could be told apart from the old one. **The user confirmed G3 typed it and all seven G keys
open the right apps.** So the blob layout, event types 9/0x0A and the "delay after event"
reading all work in practice, and the old macros were replaced. Together with the receiver log
above: 0x15 works over the cable, not through the receiver.

### Input-source key (2026-12-03) — verified
G8 (slot #53) set to the consumer slot `30 9d 02` (HID consumer usage 0x029D, "AC Next Keyboard
Layout Select"; CLI name `NextLayout`) through the receiver. **The user confirmed pressing it switches the
macOS input source** (Australian ↔ Ukrainian-PC; the Mac has "Press 🌐 key to: Change Input Source",
and Ctrl+Space is disabled). So the firmware passes 16-bit consumer usages above 0xFF, and macOS
treats 0x029D like the Globe key.
