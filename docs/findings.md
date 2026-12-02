# Findings ledger

## Device (observed on macOS, 2026-12-02)
- Connected via NuPhy 2.4 GHz USB receiver, USB VID 0x05AC PID 0x024F, bcdDevice 0x0202, full-speed (12 Mb/s).
- HID interfaces:
  - Keyboard boot interface: usage page 0x01 usage 0x06, 8-byte input reports.
  - Composite interface: keyboard (0x01/0x06), system control (0x01/0x80), consumer (0x0C/0x01),
    **vendor 0xFF1C usage 0x92**, mouse (0x01/0x02); max input/output report 64 bytes, feature 1 byte.
  - Mouse interface: 0x01/0x02, 7-byte input.
- Hypothesis: vendor page 0xFF1C/0x92 is the configuration channel.

## Vendor utility
- Source: https://nuphy.com/pages/field-console -> Google Drive file 1H8VJJB6xqBfOk_HuHZRzrx7zDGzgkk0B
- File: `Field Console Driver.exe`, 29,638,488 bytes, PE32 x86 GUI
- SHA-256: 35c5fdb8d6a0f301aad5a4c3fc8d9165caea54d019284e36864a7acce4398b01
