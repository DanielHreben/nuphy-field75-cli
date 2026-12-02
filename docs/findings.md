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

## Installer unpacking (static, nothing executed)
- Outer installer: NSIS v2.46.5-Unicode (requireAdministrator). Unpacked with 7-Zip -> `app.7z` -> app tree.
- Main app: `Field Console Driver.exe` (3,368,984 bytes, PE32 x86, C++ / DuiLib UI),
  SHA-256 18e4d52df12e1aa030aaff7c2bb16ccd0297770eab59590de3583b8c7a64919a.
- HID access is in the main exe (imports): SetupDiGetClassDevsW/EnumDeviceInterfaces, HidD_GetAttributes,
  HidD_GetPreparsedData, HidP_GetCaps, HidD_SetOutputReport, CreateFileW, WriteFile/ReadFile + GetOverlappedResult.
  -> Config is sent as HID output reports (WriteFile / HidD_SetOutputReport), replies read via ReadFile.
- `DefaultData/Keyboard.json` is a generic OEM template (VID 0x0C45 / PID 0x1007, chip "VS11K09A"),
  not the Field75's IDs. Contains lighting (mode/speed/brightness/RGB), key list (130 keys), system
  settings (polling rate, repeat, Win-lock) — a hint of which settings the protocol covers.
- `Update/…NRF52833_…TK01-KB_CS5BB0_V0108_20230705.exe`: firmware updater; the board/receiver use a
  Nordic nRF52833. (Not to be run; flashing is out of scope.)
- `osConfLib.dll` (x86/x64): separate SetupDi/DeviceIoControl helper — purpose TBD.

## HID report descriptor (observed, macOS IORegistry, interface 1)
Vendor collection bytes: `06 1C FF 09 92 A1 01 85 04 19 00 2A FF 00 15 00 26 FF 00 75 08 95 3F 91 00 19 00 2A FF 00 81 00 C0`
- Usage page 0xFF1C, usage 0x92, **Report ID 0x04**
- Output: 63 bytes (array, 0x00–0xFF); Input: 63 bytes — i.e. 64-byte reports including the ID byte.
- Same interface also carries keyboard (ID 1), system control (ID 2), consumer (ID 3), mouse (ID 5).
- hidapi on macOS enumerates it separately: usage_page=0xff1c usage=0x92 interface 1.

## Tooling
- Ghidra 12.2 (Homebrew) used directly in headless mode via `tools/ghidra/ExportDecomp.java`.
  REA's Ghidra provider requires 12.1.x and Hopper was blocked by macOS Automation (TCC) for the
  background REA process, so REA's native providers were not used for decompilation.

## macOS access (observed)
- hidapi 0.15.0 can open only the mouse-only interface (2); every collection on interfaces 0 and 1
  (which carry keyboard usages, incl. the 0xFF1C config collection) fails with "open failed".
- Cause: macOS Input Monitoring (TCC ListenEvent) — required to open any HID interface exposing a
  keyboard. The CLI must run from an app (terminal) that has Input Monitoring permission.

## Tooling update (2026-12-02): REA + Ghidra 12.1.4
- Remaining analysis moves back into REA (evidence IDs, unknowns ledger) per user decision.
- Ghidra 12.1.4 from the official NSA release (`ghidra_12.1.4_PUBLIC_20260921.zip`, SHA-256
  ddac49f903da9d5bac833e5cc79395098b9c33cfd3279be5f31bd00387d2d4db, matches the release notes),
  unpacked to ~/Applications/ghidra_12.1.4_PUBLIC.
- The public zip has no macOS arm64 decompiler; built `decompile`/`sleigh` from the bundled source:
  `make DEPNAMES="ghi_opt/depend sla_opt/depend" ARCH_TYPE="-arch arm64"
  ADDITIONAL_FLAGS="-mmacosx-version-min=11.0 -w" OSDIR=mac_arm_64 ghidra_opt sleigh_opt`
  → copied to Ghidra/Features/Decompiler/os/mac_arm_64/.
- REA registration in ~/.claude.json gained GHIDRA_INSTALL_DIR and JAVA_HOME (openjdk@25);
  `rea doctor` reports the ghidra provider available (12.1.4, all checks OK).
- Findings so far came from raw Ghidra 12.2 + grep and are not yet REA evidence; to be re-recorded.
- Correction: the desktop app's Code tab launches REA from
  `~/Library/Application Support/Claude/claude_desktop_config.json`, not `~/.claude.json`.
  Same two settings added there too (backup `claude_desktop_config.json.bak-before-rea-ghidra-20261202-231418`).
