"""Keymap slot encoding: [type, modifier bits, HID usage]."""

ROWS = 6  # keymap is column-major, 6 rows per column

T_KEY = 0x20
T_CONSUMER = 0x30

MODS = {0x01: "LCtrl", 0x02: "LShift", 0x04: "LAlt", 0x08: "LGui",
        0x10: "RCtrl", 0x20: "RShift", 0x40: "RAlt", 0x80: "RGui"}

USAGES = {0x28: "Enter", 0x29: "Esc", 0x2A: "Backspace", 0x2B: "Tab", 0x2C: "Space",
          0x2D: "-", 0x2E: "=", 0x2F: "[", 0x30: "]", 0x31: "\\", 0x32: "#",
          0x33: ";", 0x34: "'", 0x35: "`", 0x36: ",", 0x37: ".", 0x38: "/",
          0x39: "Caps", 0x46: "PrtSc", 0x47: "ScrLk", 0x48: "Pause", 0x49: "Ins",
          0x4A: "Home", 0x4B: "PgUp", 0x4C: "Del", 0x4D: "End", 0x4E: "PgDn",
          0x4F: "Right", 0x50: "Left", 0x51: "Down", 0x52: "Up", 0x53: "NumLk",
          0x54: "KP/", 0x55: "KP*", 0x56: "KP-", 0x57: "KP+", 0x58: "KPEnter",
          0x59: "KP1", 0x5A: "KP2", 0x5B: "KP3", 0x5C: "KP4", 0x5D: "KP5", 0x5E: "KP6",
          0x5F: "KP7", 0x60: "KP8", 0x61: "KP9", 0x62: "KP0", 0x63: "KP.",
          0x64: "ISO\\", 0x65: "Menu", 0x87: "Intl1", 0x90: "Lang1", 0x91: "Lang2"}
for i in range(26):
    USAGES[0x04 + i] = chr(ord("A") + i)
for i in range(9):
    USAGES[0x1E + i] = str(i + 1)
USAGES[0x27] = "0"
for i in range(12):
    USAGES[0x3A + i] = f"F{i + 1}"
for i in range(12):
    USAGES[0x68 + i] = f"F{i + 13}"

CONSUMER = {0xE2: "Mute", 0xE9: "Vol+", 0xEA: "Vol-", 0xCD: "Play",
            0xB5: "Next", 0xB6: "Prev", 0x6F: "Bright+", 0x70: "Bright-"}

NAME_TO_USAGE = {v.lower(): k for k, v in USAGES.items()}
NAME_TO_MOD = {v.lower(): k for k, v in MODS.items()}


def decode(slot):
    t, a, b = slot
    if slot in (b"\xff\xff\xff", b"\x00\x00\x00"):
        return None  # no switch / unassigned
    if t == T_KEY:
        parts = [MODS[m] for m in MODS if a & m]
        if b:
            parts.append(USAGES.get(b, f"0x{b:02x}"))
        return "+".join(parts) or "-"
    if t == T_CONSUMER:
        u = a | (b << 8)
        return CONSUMER.get(u, f"Media:0x{u:x}")
    return f"[{slot.hex()}]"


def encode(name):
    """'A', 'Esc', 'LCtrl', 'LCtrl+C', 'Mute' -> 3-byte slot."""
    lname = name.lower()
    for u, n in CONSUMER.items():
        if n.lower() == lname:
            return bytes([T_CONSUMER, u & 0xFF, u >> 8])
    mods, usage = 0, 0
    for part in lname.split("+"):
        if part in NAME_TO_MOD:
            mods |= NAME_TO_MOD[part]
        elif part in NAME_TO_USAGE:
            usage = NAME_TO_USAGE[part]
        else:
            raise ValueError(f"unknown key name: {part}")
    return bytes([T_KEY, mods, usage])


def slots(keymap):
    return [keymap[i:i + 3] for i in range(0, len(keymap), 3)]
