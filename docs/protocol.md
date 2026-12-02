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

Block transfers are chunked: chunk size = device max payload (device object +0x658,
expected 56 = 64-8).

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
