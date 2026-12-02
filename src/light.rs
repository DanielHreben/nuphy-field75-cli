//! Lighting record (commands 0x05 / 0x06), as handled by Field Console's
//! `CEevisionKeyboardDevice` (read FUN_00490440, write FUN_004920f0).
//!
//! The current profile is byte 0 at offset 0; each profile's record is
//! `RECORD_LEN` bytes at `profile * RECORD_LEN`. Field Console always rewrites
//! the whole record it read, so `LightRecord` keeps the raw bytes and only
//! edits the fields whose meaning is known.

use std::fmt;

pub const RECORD_LEN: usize = 0x1E;

/// Keyboard effect list from Field Console's DefaultData/default_light.json (array 0).
/// The wire value is the `value` field; `visible == false` entries are hidden in the app.
pub const MODES: [(u8, &str, bool); 31] = [
    (0, "wave", false),
    (1, "static", true),
    (2, "cloud", false),
    (3, "4color-breath", true),
    (4, "reaction", true),
    (5, "stone", true),
    (6, "traverse", true),
    (7, "scan", true),
    (8, "vortex", true),
    (9, "speed", true),
    (10, "stars", true),
    (11, "firework-open", false),
    (12, "roll", true),
    (13, "wave-bar", false),
    (14, "cartoon", false),
    (15, "rain", false),
    (16, "scan2", false),
    (17, "rain2", true),
    (18, "wave2", true),
    (19, "mix-color", true),
    (20, "reaction2", false),
    (21, "custom", true),
    (22, "firework", true),
    (23, "cloud2", true),
    (24, "off", false),
    (25, "wave-bar2", true),
    (26, "zzcc", true),
    (27, "cartoon2", true),
    (28, "zzcc2", false),
    (29, "audio", false),
    (30, "capture-color", false),
];

/// Effect that shows the 0x0B per-key colour table ("custom").
pub const MODE_CUSTOM: u8 = 0x15;

/// Modes driven by the host app; Field Console writes 0xFE ("keep") instead of these.
const HOST_DRIVEN: [u8; 2] = [0x1D, 0x1E];

#[derive(Clone, PartialEq, Eq)]
pub struct LightRecord(pub [u8; RECORD_LEN]);

impl LightRecord {
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        Some(LightRecord(b.try_into().ok()?))
    }
    pub fn mode(&self) -> u8 {
        self.0[1]
    }
    pub fn brightness(&self) -> u8 {
        self.0[2]
    }
    /// UI speed (the record stores `4 - speed`).
    pub fn speed(&self) -> u8 {
        4u8.wrapping_sub(self.0[3])
    }
    pub fn multicolor(&self) -> bool {
        self.0[5] != 0
    }
    pub fn rgb(&self) -> [u8; 3] {
        [self.0[6], self.0[7], self.0[8]]
    }
    /// Byte 0x19 (UI +0x17ec): the 0x0B per-key table is written at `page * 0x200`.
    pub fn per_key_page(&self) -> u8 {
        self.0[0x19]
    }

    pub fn set_mode(&mut self, m: u8) -> Result<(), String> {
        if HOST_DRIVEN.contains(&m) {
            return Err(format!(
                "mode {m} needs the host app running; not supported"
            ));
        }
        if !MODES.iter().any(|(v, ..)| *v == m) {
            return Err(format!("unknown mode {m}"));
        }
        self.0[1] = m;
        Ok(())
    }
    pub fn set_brightness(&mut self, b: u8) -> Result<(), String> {
        if b > 4 {
            return Err("brightness is 0..=4".into());
        }
        self.0[2] = b;
        Ok(())
    }
    pub fn set_speed(&mut self, s: u8) -> Result<(), String> {
        if s > 4 {
            return Err("speed is 0..=4".into());
        }
        self.0[3] = 4 - s;
        Ok(())
    }
    pub fn set_rgb(&mut self, rgb: [u8; 3]) {
        self.0[5] = 0;
        self.0[6..9].copy_from_slice(&rgb);
    }
}

pub fn mode_name(m: u8) -> String {
    MODES
        .iter()
        .find(|(v, ..)| *v == m)
        .map(|(_, n, _)| n.to_string())
        .unwrap_or_else(|| format!("{m:#04x}"))
}

pub fn parse_mode(s: &str) -> Result<u8, String> {
    if let Ok(n) = s.parse::<u8>() {
        return Ok(n);
    }
    MODES
        .iter()
        .find(|(_, n, _)| n.eq_ignore_ascii_case(s))
        .map(|(v, ..)| *v)
        .ok_or_else(|| format!("unknown mode '{s}' (see `light --modes`)"))
}

pub fn parse_rgb(s: &str) -> Result<[u8; 3], String> {
    let h = s.trim_start_matches('#');
    if h.len() != 6 {
        return Err("colour is RRGGBB hex".into());
    }
    let v = u32::from_str_radix(h, 16).map_err(|_| "colour is RRGGBB hex".to_string())?;
    Ok([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

impl fmt::Display for LightRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b] = self.rgb();
        writeln!(
            f,
            "mode:       {} ({})",
            mode_name(self.mode()),
            self.mode()
        )?;
        writeln!(f, "brightness: {}", self.brightness())?;
        writeln!(f, "speed:      {}", self.speed())?;
        write!(
            f,
            "colour:     {}",
            if self.multicolor() {
                "multicolour".to_string()
            } else {
                format!("#{r:02x}{g:02x}{b:02x}")
            }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Profile-0 record read from a Field75 on 2026-12-02 (first 10 bytes observed;
    /// the rest as logged in docs/protocol.md).
    fn observed() -> LightRecord {
        let mut b = [0u8; RECORD_LEN];
        b[..10].copy_from_slice(&[0x00, 0x01, 0x02, 0x02, 0x00, 0x00, 0x00, 0x99, 0xff, 0x07]);
        LightRecord(b)
    }

    #[test]
    fn decodes_observed_record() {
        let r = observed();
        assert_eq!(mode_name(r.mode()), "static");
        assert_eq!(r.brightness(), 2);
        assert_eq!(r.speed(), 2);
        assert!(!r.multicolor());
        assert_eq!(r.rgb(), [0x00, 0x99, 0xff]);
    }

    #[test]
    fn edits_touch_only_their_bytes() {
        let mut r = observed();
        let before = r.0;
        r.set_speed(4).unwrap();
        r.set_rgb([1, 2, 3]);
        r.set_mode(parse_mode("wave2").unwrap()).unwrap();
        assert_eq!(r.0[3], 0);
        assert_eq!(&r.0[6..9], &[1, 2, 3]);
        assert_eq!(r.0[1], 18);
        for i in (0..RECORD_LEN).filter(|i| ![1, 3, 5, 6, 7, 8].contains(i)) {
            assert_eq!(r.0[i], before[i], "byte {i}");
        }
        assert!(r.set_mode(0x1D).is_err());
        assert!(r.set_brightness(5).is_err());
        assert_eq!(parse_rgb("#0099ff").unwrap(), [0, 0x99, 0xff]);
    }
}
