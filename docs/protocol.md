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
| 0x05 | FUN_0047a730 | read | paired with 0x06 |
| 0x06 | FUN_0047a4b0 | write | paired with 0x05 |
| 0x07 | FUN_00479a00 | read 512 B | stored at dev+0x1cb8 — likely keymap (layer 0) |
| 0x09 | FUN_00479270 | write | likely keymap write (pairs with 0x07) |
| 0x0B | FUN_00479f50 | write | offset = param_3*param_4+… (indexed slots — macros?) |
| 0x15 | FUN_00479530 | write | |
| 0x17 | FUN_004797c0 | write | |
| 0x1A | FUN_0047a9c0 | read (len,offset from caller) | |
| 0x1B | FUN_00479ca0 | read 512 B | stored at dev+0x1eb8 — likely Fn-layer keymap |
| 0x1C | FUN_00478d80 | none | |
| 0xAA | FUN_0047abb0 | none | |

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
