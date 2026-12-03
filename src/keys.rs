//! Keymap slot encoding: 3 bytes `[type, a, b]`, stored column-major, 6 rows per column.

use std::fmt;

pub const ROWS: usize = 6;
pub const SLOT_LEN: usize = 3;

const T_KEY: u8 = 0x20;
const T_CONSUMER: u8 = 0x30;
/// `70 index mode`: play macro `index` (see macros::Play).
pub const T_MACRO: u8 = 0x70;
/// `71 index times`: play macro `index` a number of times.
pub const T_MACRO_TIMES: u8 = 0x71;

const MODS: [(u8, &str); 8] = [
    (0x01, "LCtrl"),
    (0x02, "LShift"),
    (0x04, "LAlt"),
    (0x08, "LGui"),
    (0x10, "RCtrl"),
    (0x20, "RShift"),
    (0x40, "RAlt"),
    (0x80, "RGui"),
];

const CONSUMER: [(u16, &str); 9] = [
    (0xE2, "Mute"),
    (0xE9, "Vol+"),
    (0xEA, "Vol-"),
    (0xCD, "Play"),
    (0xB5, "Next"),
    (0xB6, "Prev"),
    (0x6F, "Bright+"),
    (0x70, "Bright-"),
    (0x29D, "NextLayout"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// `ff ff ff`: no switch at this matrix position.
    Absent,
    /// `00 00 00`: position exists but nothing is assigned.
    Unassigned,
    /// `20 mods usage`: keyboard page key, optionally with modifiers.
    Key { mods: u8, usage: u8 },
    /// `30 lo hi`: consumer page usage (media keys).
    Consumer(u16),
    /// Anything not yet understood (e.g. 0xA0 / 0xD0 Fn and BT-slot functions).
    Raw([u8; 3]),
}

impl Slot {
    pub fn decode(b: [u8; 3]) -> Slot {
        match b {
            [0xFF, 0xFF, 0xFF] => Slot::Absent,
            [0, 0, 0] => Slot::Unassigned,
            [T_KEY, mods, usage] => Slot::Key { mods, usage },
            [T_CONSUMER, lo, hi] => Slot::Consumer(u16::from_le_bytes([lo, hi])),
            other => Slot::Raw(other),
        }
    }

    pub fn encode(self) -> [u8; 3] {
        match self {
            Slot::Absent => [0xFF; 3],
            Slot::Unassigned => [0; 3],
            Slot::Key { mods, usage } => [T_KEY, mods, usage],
            Slot::Consumer(u) => {
                let [lo, hi] = u.to_le_bytes();
                [T_CONSUMER, lo, hi]
            }
            Slot::Raw(b) => b,
        }
    }

    /// True for slots that correspond to a physical key.
    pub fn is_present(self) -> bool {
        !matches!(self, Slot::Absent | Slot::Unassigned)
    }

    /// Parse names like `A`, `Esc`, `LCtrl`, `LCtrl+C`, `Mute` (case-insensitive).
    pub fn parse(name: &str) -> Result<Slot, String> {
        if let Some(&(u, _)) = CONSUMER.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)) {
            return Ok(Slot::Consumer(u));
        }
        // Any consumer-page usage, as `keymap` prints unnamed ones: Media:0x29d
        if let Some(h) = name
            .strip_prefix("Media:")
            .or_else(|| name.strip_prefix("media:"))
        {
            let u = u16::from_str_radix(h.trim_start_matches("0x"), 16)
                .map_err(|_| format!("bad consumer usage '{h}' (hex, e.g. Media:0x29d)"))?;
            return Ok(Slot::Consumer(u));
        }
        let (mut mods, mut usage) = (0u8, 0u8);
        for part in name.split('+') {
            if let Some(&(m, _)) = MODS.iter().find(|(_, n)| n.eq_ignore_ascii_case(part)) {
                mods |= m;
            } else if let Some(u) = usage_from_name(part) {
                if usage != 0 {
                    return Err(format!("more than one key in '{name}'"));
                }
                usage = u;
            } else {
                return Err(format!("unknown key name '{part}'"));
            }
        }
        Ok(Slot::Key { mods, usage })
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Slot::Absent | Slot::Unassigned => write!(f, ""),
            Slot::Key { mods, usage } => {
                let mut parts: Vec<String> = MODS
                    .iter()
                    .filter(|(m, _)| mods & m != 0)
                    .map(|(_, n)| n.to_string())
                    .collect();
                if usage != 0 {
                    parts.push(usage_name(usage));
                }
                write!(
                    f,
                    "{}",
                    if parts.is_empty() {
                        "-".into()
                    } else {
                        parts.join("+")
                    }
                )
            }
            Slot::Consumer(u) => match CONSUMER.iter().find(|(c, _)| *c == u) {
                Some((_, n)) => write!(f, "{n}"),
                None => write!(f, "Media:{u:#x}"),
            },
            Slot::Raw([T_MACRO | T_MACRO_TIMES, i, _]) => write!(f, "Macro{i}"),
            // Factory function of the G keys: G-key N is `d0 a2 0N` (verified 2026-12-03 for G1–G7).
            Slot::Raw([0xD0, 0xA2, n @ 1..=8]) => write!(f, "G{n}"),
            Slot::Raw(b) => write!(f, "[{:02x}{:02x}{:02x}]", b[0], b[1], b[2]),
        }
    }
}

const NAMED: [(u8, &str); 46] = [
    (0x28, "Enter"),
    (0x29, "Esc"),
    (0x2A, "Backspace"),
    (0x2B, "Tab"),
    (0x2C, "Space"),
    (0x2D, "-"),
    (0x2E, "="),
    (0x2F, "["),
    (0x30, "]"),
    (0x31, "\\"),
    (0x32, "#"),
    (0x33, ";"),
    (0x34, "'"),
    (0x35, "`"),
    (0x36, ","),
    (0x37, "."),
    (0x38, "/"),
    (0x39, "Caps"),
    (0x46, "PrtSc"),
    (0x47, "ScrLk"),
    (0x48, "Pause"),
    (0x49, "Ins"),
    (0x4A, "Home"),
    (0x4B, "PgUp"),
    (0x4C, "Del"),
    (0x4D, "End"),
    (0x4E, "PgDn"),
    (0x4F, "Right"),
    (0x50, "Left"),
    (0x51, "Down"),
    (0x52, "Up"),
    (0x53, "NumLk"),
    (0x54, "KP/"),
    (0x55, "KP*"),
    (0x56, "KP-"),
    (0x57, "KP+"),
    (0x58, "KPEnter"),
    (0x62, "KP0"),
    (0x63, "KP."),
    (0x64, "ISO\\"),
    (0x65, "Menu"),
    (0x87, "Intl1"),
    (0x90, "Lang1"),
    (0x91, "Lang2"),
    (0x85, "KP,"),
    (0x27, "0"),
];

pub fn usage_name(u: u8) -> String {
    match u {
        0x04..=0x1D => ((b'A' + (u - 0x04)) as char).to_string(),
        0x1E..=0x26 => (u - 0x1D).to_string(),
        0x3A..=0x45 => format!("F{}", u - 0x39),
        0x59..=0x61 => format!("KP{}", u - 0x58),
        0x68..=0x73 => format!("F{}", u - 0x5B),
        _ => NAMED
            .iter()
            .find(|(c, _)| *c == u)
            .map(|(_, n)| n.to_string())
            .unwrap_or_else(|| format!("{u:#04x}")),
    }
}

fn usage_from_name(name: &str) -> Option<u8> {
    (0x04..=0xE7u8).find(|&u| usage_name(u).eq_ignore_ascii_case(name))
}

pub fn slots(keymap: &[u8]) -> Vec<Slot> {
    keymap
        .as_chunks::<SLOT_LEN>()
        .0
        .iter()
        .map(|c| Slot::decode(*c))
        .collect()
}

pub fn encode_all(slots: &[Slot]) -> Vec<u8> {
    slots.iter().flat_map(|s| s.encode()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Base keymap read from a Field75 on 2026-12-02.
    const FIXTURE: &str = include_str!("../tests/fixtures/keymap-2026-12-02.hex");

    fn fixture() -> Vec<u8> {
        let s: String = FIXTURE.split_whitespace().collect();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn fixture_has_170_slots_and_known_first_column() {
        let s = slots(&fixture());
        assert_eq!(s.len(), 170);
        let col0: Vec<String> = s[..ROWS].iter().map(|x| x.to_string()).collect();
        assert_eq!(col0, ["Esc", "`", "Tab", "Caps", "LShift", "LCtrl"]);
        assert_eq!(s[114], Slot::Consumer(0xE2));
        assert_eq!(s[114].to_string(), "Mute");
    }

    #[test]
    fn decode_encode_roundtrips_fixture() {
        let raw = fixture();
        assert_eq!(encode_all(&slots(&raw)), raw);
    }

    #[test]
    fn parse_names() {
        assert_eq!(Slot::parse("esc").unwrap().encode(), [0x20, 0x00, 0x29]);
        assert_eq!(Slot::parse("LCtrl").unwrap().encode(), [0x20, 0x01, 0x00]);
        assert_eq!(Slot::parse("LCtrl+C").unwrap().encode(), [0x20, 0x01, 0x06]);
        assert_eq!(
            Slot::parse("NextLayout").unwrap().encode(),
            [0x30, 0x9D, 0x02]
        );
        assert_eq!(
            Slot::parse("Media:0x29d").unwrap().encode(),
            [0x30, 0x9D, 0x02]
        );
        assert_eq!(Slot::parse("F12").unwrap().encode(), [0x20, 0x00, 0x45]);
        assert_eq!(Slot::parse("1").unwrap().encode(), [0x20, 0x00, 0x1E]);
        assert_eq!(Slot::parse("Mute").unwrap().encode(), [0x30, 0xE2, 0x00]);
        assert!(Slot::parse("Nope").is_err());
        assert!(Slot::parse("A+B").is_err());
    }

    #[test]
    fn names_roundtrip_for_every_named_usage() {
        for u in 0x04..=0x73u8 {
            let n = usage_name(u);
            if !n.starts_with("0x") {
                assert_eq!(usage_from_name(&n), Some(u), "{n}");
            }
        }
    }
}
