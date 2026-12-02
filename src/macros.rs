//! Macro table (command 0x15), as built by Field Console's FUN_00491470 and sent by
//! FUN_00479530 inside one BEGIN…END session.
//!
//! Layout (all u16 little-endian):
//!
//! ```text
//! 0x00  0x55AA magic
//! 0x02  total length = 0x10 + count*6 + Σ events*4
//! 0x04  macro count
//! 0x06  zeros up to 0x10
//! 0x10  count × u16 offset of each macro (from the start of the blob)
//! ....  per macro: u16 event count, 2 bytes (0), then 4-byte events
//!       [delay lo, delay hi, type | 0x80 if down, button]
//! ```
//!
//! Event types, from the recorder's lookup tables (keyboard 0x6c4ea0, mouse 0x6c4e40):
//! 9 = modifier (button = HID modifier bit, LCtrl 0x01 … RGui 0x80),
//! 0x0A = key (button = HID keyboard usage), 1 = mouse button (bit, left 0x01).
//!
//! The keyboard has no command to read macros back, so the CLI keeps them locally.

use crate::keys::{self, Slot};

pub const MAGIC: u16 = 0x55AA;
const HEADER: usize = 0x10;

const T_MOUSE: u8 = 0x01;
const T_MOD: u8 = 0x09;
const T_KEY: u8 = 0x0A;
const DOWN: u8 = 0x80;

/// Mouse buttons as the recorder's mouse table encodes them.
const MOUSE: [(u8, &str); 5] = [
    (0x01, "mouse-left"),
    (0x02, "mouse-right"),
    (0x04, "mouse-middle"),
    (0x08, "mouse-back"),
    (0x10, "mouse-forward"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Key(u8),
    Mod(u8),
    Mouse(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub input: Input,
    pub down: bool,
    pub delay: u16,
}

impl Event {
    pub fn encode(self) -> [u8; 4] {
        let (t, b) = match self.input {
            Input::Key(u) => (T_KEY, u),
            Input::Mod(m) => (T_MOD, m),
            Input::Mouse(m) => (T_MOUSE, m),
        };
        let [lo, hi] = self.delay.to_le_bytes();
        [lo, hi, t | if self.down { DOWN } else { 0 }, b]
    }
}

/// Bytes the encoded table takes.
pub fn table_len(macros: &[Vec<Event>]) -> usize {
    HEADER + macros.len() * 6 + macros.iter().map(|m| m.len() * 4).sum::<usize>()
}

/// Build the 0x15 payload.
pub fn encode(macros: &[Vec<Event>]) -> Result<Vec<u8>, String> {
    let total = table_len(macros);
    if total > u16::MAX as usize {
        return Err("macro table too large".into());
    }
    let mut b = vec![0u8; total];
    b[0..2].copy_from_slice(&MAGIC.to_le_bytes());
    b[2..4].copy_from_slice(&(total as u16).to_le_bytes());
    b[4..6].copy_from_slice(&(macros.len() as u16).to_le_bytes());
    let mut at = HEADER + macros.len() * 2;
    for (i, m) in macros.iter().enumerate() {
        b[HEADER + i * 2..HEADER + i * 2 + 2].copy_from_slice(&(at as u16).to_le_bytes());
        b[at..at + 2].copy_from_slice(&(m.len() as u16).to_le_bytes());
        at += 4;
        for e in m {
            b[at..at + 4].copy_from_slice(&e.encode());
            at += 4;
        }
    }
    Ok(b)
}

fn parse_input(name: &str) -> Result<Vec<Input>, String> {
    if let Some(&(m, _)) = MOUSE.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)) {
        return Ok(vec![Input::Mouse(m)]);
    }
    match Slot::parse(name)? {
        Slot::Key { mods, usage } => {
            let mut v: Vec<Input> = (0..8)
                .map(|i| 1u8 << i)
                .filter(|m| mods & m != 0)
                .map(Input::Mod)
                .collect();
            if usage != 0 {
                v.push(Input::Key(usage));
            }
            Ok(v)
        }
        _ => Err(format!(
            "'{name}' can't be used in a macro (keyboard keys and mouse buttons only)"
        )),
    }
}

/// Parse a macro written as space-separated steps:
///
/// - `A`, `LCtrl+C`, `mouse-left`: press and release (modifiers first, released last)
/// - `down:LShift`, `up:LShift`: press or release only
/// - `text:firefox`: type a word (letters, digits, punctuation; no spaces — use `Space`)
/// - `50ms`: set the delay of the previous event (default `gap` ms)
pub fn parse(spec: &str, gap: u16) -> Result<Vec<Event>, String> {
    let mut ev: Vec<Event> = Vec::new();
    for tok in spec.split_whitespace() {
        if let Some(ms) = tok.strip_suffix("ms") {
            let ms: u16 = ms.parse().map_err(|_| format!("bad delay '{tok}'"))?;
            ev.last_mut()
                .ok_or("a delay needs an event before it")?
                .delay = ms;
            continue;
        }
        if let Some(text) = tok.strip_prefix("text:") {
            for c in text.chars() {
                let name = c.to_string();
                let mut inputs = parse_input(&name).map_err(|_| format!("can't type '{c}'"))?;
                if c.is_ascii_uppercase() {
                    inputs.insert(0, Input::Mod(0x02)); // LShift
                }
                inputs.iter().for_each(|&i| {
                    ev.push(Event {
                        input: i,
                        down: true,
                        delay: gap,
                    })
                });
                inputs.iter().rev().for_each(|&i| {
                    ev.push(Event {
                        input: i,
                        down: false,
                        delay: gap,
                    })
                });
            }
            continue;
        }
        let (only, name) = match tok.split_once(':') {
            Some(("down", n)) => (Some(true), n),
            Some(("up", n)) => (Some(false), n),
            _ => (None, tok),
        };
        let inputs = parse_input(name)?;
        let push = |ev: &mut Vec<Event>, input, down| {
            ev.push(Event {
                input,
                down,
                delay: gap,
            })
        };
        match only {
            Some(down) => inputs.iter().for_each(|&i| push(&mut ev, i, down)),
            None => {
                inputs.iter().for_each(|&i| push(&mut ev, i, true));
                inputs.iter().rev().for_each(|&i| push(&mut ev, i, false));
            }
        }
    }
    if ev.is_empty() {
        return Err("empty macro".into());
    }
    Ok(ev)
}

/// Readable form of a macro, one token per event.
pub fn describe(ev: &[Event]) -> String {
    ev.iter()
        .map(|e| {
            let n = match e.input {
                Input::Key(u) => keys::usage_name(u),
                Input::Mod(m) => Slot::Key { mods: m, usage: 0 }.to_string(),
                Input::Mouse(m) => MOUSE
                    .iter()
                    .find(|(b, _)| *b == m)
                    .map_or(format!("mouse:{m:#x}"), |(_, n)| n.to_string()),
            };
            format!("{}{n}/{}ms", if e.down { "↓" } else { "↑" }, e.delay)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// How a key bound to a macro plays it. Slot `[0x70, index, mode]` for the first four
/// (the order of Field Console's "release" combo), `[0x71, index, n]` for "n times"
/// (FUN_00410720 builds the slot, FUN_00411320 decodes it). What the firmware does for each
/// mode is only known from the UI labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    /// "Regular"
    Normal,
    /// "Release Stop"
    ReleaseStop,
    /// "Press Down"
    Press,
    /// "Release Immediately"
    ReleaseNow,
    /// "Stop after the specified number of times" (1..=255)
    Times(u8),
}

pub const PLAY_NAMES: [&str; 4] = ["normal", "release-stop", "press", "release-now"];

impl Play {
    pub fn parse(s: &str) -> Result<Play, String> {
        if let Some(i) = PLAY_NAMES.iter().position(|n| n.eq_ignore_ascii_case(s)) {
            return Ok(Play::from_mode(i as u8));
        }
        match s.parse::<u8>() {
            Ok(n) if n >= 1 => Ok(Play::Times(n)),
            _ => Err(format!(
                "play mode is {} or a repeat count 1..=255",
                PLAY_NAMES.join(", ")
            )),
        }
    }
    fn from_mode(m: u8) -> Play {
        match m {
            1 => Play::ReleaseStop,
            2 => Play::Press,
            3 => Play::ReleaseNow,
            _ => Play::Normal,
        }
    }
    pub fn slot(self, index: u8) -> Slot {
        let (t, p) = match self {
            Play::Normal => (keys::T_MACRO, 0),
            Play::ReleaseStop => (keys::T_MACRO, 1),
            Play::Press => (keys::T_MACRO, 2),
            Play::ReleaseNow => (keys::T_MACRO, 3),
            Play::Times(n) => (keys::T_MACRO_TIMES, n),
        };
        Slot::Raw([t, index, p])
    }
    /// Decode a macro slot into (macro index, play mode).
    pub fn of_slot(s: Slot) -> Option<(u8, Play)> {
        match s.encode() {
            [keys::T_MACRO, i, m] => Some((i, Play::from_mode(m))),
            [keys::T_MACRO_TIMES, i, n] => Some((i, Play::Times(n))),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_expands_mods_first() {
        let ev = parse("LCtrl+C 30ms", 10).unwrap();
        let enc: Vec<[u8; 4]> = ev.iter().map(|e| e.encode()).collect();
        assert_eq!(
            enc,
            vec![
                [10, 0, 0x89, 0x01],
                [10, 0, 0x8A, 0x06],
                [10, 0, 0x0A, 0x06],
                [30, 0, 0x09, 0x01]
            ]
        );
    }

    #[test]
    fn down_up_and_mouse() {
        let ev = parse("down:LShift A up:LShift mouse-right", 5).unwrap();
        assert_eq!(ev.len(), 6);
        assert_eq!(ev[0].encode(), [5, 0, 0x89, 0x02]);
        assert_eq!(ev[3].encode(), [5, 0, 0x09, 0x02]);
        assert_eq!(ev[4].encode(), [5, 0, 0x81, 0x02]);
        assert!(parse("Mute", 5).is_err());
        assert!(parse("40ms", 5).is_err());
    }

    #[test]
    fn text_types_each_char() {
        let ev = parse("text:aB1", 5).unwrap();
        let enc: Vec<[u8; 4]> = ev.iter().map(|e| e.encode()).collect();
        assert_eq!(
            enc,
            vec![
                [5, 0, 0x8A, 0x04],
                [5, 0, 0x0A, 0x04],
                [5, 0, 0x89, 0x02],
                [5, 0, 0x8A, 0x05],
                [5, 0, 0x0A, 0x05],
                [5, 0, 0x09, 0x02],
                [5, 0, 0x8A, 0x1E],
                [5, 0, 0x0A, 0x1E],
            ]
        );
        assert!(parse("text:é", 5).is_err());
    }

    #[test]
    fn table_layout() {
        let a = parse("A", 1).unwrap(); // 2 events
        let b = parse("B C", 2).unwrap(); // 4 events
        let t = encode(&[a, b]).unwrap();
        // 0x10 + 2*6 + 6*4 = 52
        assert_eq!(t.len(), 52);
        assert_eq!(&t[0..6], &[0xAA, 0x55, 52, 0, 2, 0]);
        assert!(t[6..16].iter().all(|&x| x == 0));
        assert_eq!(&t[16..20], &[20, 0, 32, 0]); // offsets: 0x10 + 2*2, then + 4 + 2*4
        assert_eq!(&t[20..24], &[2, 0, 0, 0]);
        assert_eq!(&t[24..28], &[1, 0, 0x8A, 0x04]);
        assert_eq!(&t[32..36], &[4, 0, 0, 0]);
        assert_eq!(&t[36..40], &[2, 0, 0x8A, 0x05]);
    }

    #[test]
    fn play_slots() {
        assert_eq!(Play::parse("press").unwrap().slot(3).encode(), [0x70, 3, 2]);
        assert_eq!(Play::parse("5").unwrap().slot(0).encode(), [0x71, 0, 5]);
        assert_eq!(
            Play::of_slot(Slot::decode([0x71, 2, 9])),
            Some((2, Play::Times(9)))
        );
        assert!(Play::parse("0").is_err());
    }
}
