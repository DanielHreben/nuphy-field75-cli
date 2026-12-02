//! Wire format of the Field75 config channel (see docs/protocol.md).

use std::fmt;

pub const REPORT_ID: u8 = 0x04;
pub const REPORT_LEN: usize = 64;
pub const HEADER_LEN: usize = 8;
pub const MAX_PAYLOAD: usize = REPORT_LEN - HEADER_LEN;

/// Commands recovered from Field Console. Unknown-purpose ones keep their raw names.
#[allow(dead_code)] // full command set documented here; not all are wired to the CLI yet
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    Begin = 0x01,
    End = 0x02,
    Info = 0x03,
    /// Lighting/profile settings read: offset 0 = current profile, then 0x1E bytes per profile.
    LightRead = 0x05,
    /// Lighting/profile settings write: 0x15 bytes at `profile << 6`.
    LightWrite = 0x06,
    /// Factory keymap (read-only reference). Field Console uses it only to find which
    /// matrix slot each key occupies; it never reflects writes made with 0x09.
    DefaultKeymapRead = 0x07,
    /// Write the full active keymap (there is no command to read it back).
    KeymapWrite = 0x09,
    /// Per-key RGB table write (510 B, [R,G,B] per LED index); used in lighting mode 0x15.
    PerKeyRgbWrite = 0x0B,
    /// Macro table write: 0x55AA header, offset table, 4-byte events (see docs/protocol.md).
    MacroWrite = 0x15,
    /// "ShootData" gaming-macro upload (generic OEM feature; not used).
    ShootDataWrite = 0x17,
    /// 6-byte status record.
    StatusRead = 0x1A,
    /// Per-slot byte table (FUN_004925a0); all zero on the tested board. Purpose TBD.
    SlotTableRead = 0x1B,
    /// Light state sync on light toggle / suspend / resume (candidate meaning).
    LightSync = 0x1C,
    /// Receiver-mode link check: reply payload[0] == 0xFF means the keyboard is reachable.
    /// Field Console sends it before BEGIN, before writes and before END in that mode.
    LinkReady = 0xAA,
}

/// A 64-byte output report: [id, csum_lo, csum_hi, cmd, len, off_lo, off_hi, 0, payload…].
#[derive(Clone, PartialEq, Eq)]
pub struct Request([u8; REPORT_LEN]);

impl Request {
    pub fn new(cmd: Command, offset: u16, payload: &[u8]) -> Self {
        Self::with_len(cmd, payload.len() as u8, offset, payload)
    }

    /// For reads the length field is the number of bytes wanted, with no payload.
    pub fn read(cmd: Command, offset: u16, len: u8) -> Self {
        Self::with_len(cmd, len, offset, &[])
    }

    fn with_len(cmd: Command, len: u8, offset: u16, payload: &[u8]) -> Self {
        assert!(payload.len() <= MAX_PAYLOAD, "payload too large");
        let mut b = [0u8; REPORT_LEN];
        b[0] = REPORT_ID;
        b[3] = cmd as u8;
        b[4] = len;
        b[5..7].copy_from_slice(&offset.to_le_bytes());
        b[HEADER_LEN..HEADER_LEN + payload.len()].copy_from_slice(payload);
        let sum: u16 = b[3..].iter().fold(0u16, |a, &x| a.wrapping_add(x as u16));
        b[1..3].copy_from_slice(&sum.to_le_bytes());
        Request(b)
    }

    pub fn bytes(&self) -> &[u8; REPORT_LEN] {
        &self.0
    }

    pub fn command(&self) -> u8 {
        self.0[3]
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Request({})", hex(&self.0[..HEADER_LEN]))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReplyError {
    Short(usize),
    WrongCommand { sent: u8, got: u8 },
    Device(u8),
}

impl fmt::Display for ReplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReplyError::Short(n) => write!(f, "short reply ({n} bytes)"),
            ReplyError::WrongCommand { sent, got } => {
                write!(f, "reply for cmd {got:#04x}, expected {sent:#04x}")
            }
            ReplyError::Device(s) => write!(f, "device reported error status {s:#04x}"),
        }
    }
}

impl std::error::Error for ReplyError {}

/// A validated input report. Status byte 7: 0x01 ok; 0xFE/0xFF error.
pub struct Reply([u8; REPORT_LEN]);

impl Reply {
    pub fn parse(req: &Request, raw: &[u8]) -> Result<Self, ReplyError> {
        if raw.len() < HEADER_LEN {
            return Err(ReplyError::Short(raw.len()));
        }
        if raw[3] != req.command() {
            return Err(ReplyError::WrongCommand {
                sent: req.command(),
                got: raw[3],
            });
        }
        if matches!(raw[7], 0xFE | 0xFF) {
            return Err(ReplyError::Device(raw[7]));
        }
        let mut b = [0u8; REPORT_LEN];
        b[..raw.len().min(REPORT_LEN)].copy_from_slice(&raw[..raw.len().min(REPORT_LEN)]);
        Ok(Reply(b))
    }

    pub fn payload(&self, len: usize) -> &[u8] {
        &self.0[HEADER_LEN..HEADER_LEN + len.min(MAX_PAYLOAD)]
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|h| u8::from_str_radix(h, 16).unwrap())
            .collect()
    }

    // Bytes captured from the real keyboard on 2026-12-02.
    #[test]
    fn begin_matches_capture() {
        let r = Request::new(Command::Begin, 0, &[]);
        assert_eq!(&r.bytes()[..8], unhex("04 01 00 01 00 00 00 00").as_slice());
    }

    #[test]
    fn info_read_matches_capture() {
        let r = Request::read(Command::Info, 0, 0x22);
        assert_eq!(&r.bytes()[..8], unhex("04 25 00 03 22 00 00 00").as_slice());
    }

    #[test]
    fn checksum_covers_offset_and_payload() {
        let r = Request::new(Command::KeymapWrite, 0x0118, &[0x20, 0x00, 0x29]);
        let b = r.bytes();
        let sum = 0x09u16 + 3 + 0x18 + 0x01 + 0x20 + 0x29;
        assert_eq!(u16::from_le_bytes([b[1], b[2]]), sum);
        assert_eq!(&b[5..7], &[0x18, 0x01]);
    }

    #[test]
    fn reply_ok_and_errors() {
        let req = Request::read(Command::Info, 0, 0x22);
        let ok = unhex("04 00 00 03 22 00 00 01 aa 55 00 00 ff aa 18 00");
        assert_eq!(
            Reply::parse(&req, &ok).unwrap().payload(4),
            &[0xaa, 0x55, 0, 0]
        );
        let mut bad = ok.clone();
        bad[7] = 0xFF;
        assert_eq!(
            Reply::parse(&req, &bad).err(),
            Some(ReplyError::Device(0xFF))
        );
        let mut wrong = ok.clone();
        wrong[3] = 0x07;
        assert!(matches!(
            Reply::parse(&req, &wrong),
            Err(ReplyError::WrongCommand { .. })
        ));
        assert_eq!(
            Reply::parse(&req, &ok[..4]).err(),
            Some(ReplyError::Short(4))
        );
    }
}
