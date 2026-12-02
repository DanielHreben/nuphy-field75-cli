//! HID transport and session handling.

use std::{thread, time::Duration};

use anyhow::{anyhow, bail, Context, Result};
use hidapi::{HidApi, HidDevice};

use crate::light::{LightRecord, RECORD_LEN};
use crate::packet::{Command, Reply, Request, REPORT_LEN};

pub const VID: u16 = 0x05AC;
pub const PID: u16 = 0x024F;
const USAGE_PAGE: u16 = 0xFF1C;
const USAGE: u16 = 0x92;
const TIMEOUT_MS: i32 = 1000;
const INFO_LEN: u8 = 0x22;

/// Chunk size per transfer. 24 is what the 2.4 GHz receiver needs (56-byte chunks come
/// back misaligned there); Field Console uses 56 only in its other connection mode.
const CHUNK: usize = 24;

pub struct Field75 {
    dev: HidDevice,
}

/// An open BEGIN…END session. END is sent on drop, even on error paths.
pub struct Session<'a> {
    kb: &'a Field75,
}

impl Field75 {
    pub fn open() -> Result<Self> {
        let api = HidApi::new().context("initialising hidapi")?;
        // Default on macOS is exclusive (seize), which fails on a keyboard in use
        // and would take it away from the OS if it succeeded.
        #[cfg(target_os = "macos")]
        api.set_open_exclusive(false);
        let info = api
            .device_list()
            .find(|d| {
                d.vendor_id() == VID
                    && d.product_id() == PID
                    && d.usage_page() == USAGE_PAGE
                    && d.usage() == USAGE
            })
            .ok_or_else(|| anyhow!("NuPhy Field75 config interface not found"))?;
        let dev = api.open_path(info.path()).context(
            "cannot open the keyboard's config interface; grant Input Monitoring to your \
             terminal in System Settings > Privacy & Security",
        )?;
        Ok(Field75 { dev })
    }

    pub fn session(&self) -> Result<Session<'_>> {
        self.link_ready()?;
        self.xfer(&Request::new(Command::Begin, 0, &[]))?;
        Ok(Session { kb: self })
    }

    /// 0xAA handshake used by Field Console over the 2.4 GHz receiver.
    fn link_ready(&self) -> Result<()> {
        let r = self.xfer(&Request::new(Command::LinkReady, 0, &[]))?;
        if r.payload(1)[0] != 0xFF {
            bail!("keyboard not reachable through the receiver (is it awake?)");
        }
        Ok(())
    }

    fn xfer(&self, req: &Request) -> Result<Reply> {
        self.dev.write(req.bytes()).context("HID write")?;
        let mut buf = [0u8; REPORT_LEN];
        let n = self.dev.read_timeout(&mut buf, TIMEOUT_MS).context("HID read")?;
        Ok(Reply::parse(req, &buf[..n])?)
    }
}

impl Session<'_> {
    pub fn read_block(&self, cmd: Command, size: usize) -> Result<Vec<u8>> {
        self.read_at(cmd, 0, size)
    }

    /// Read `size` bytes starting at `base`, in CHUNK-sized transfers.
    pub fn read_at(&self, cmd: Command, base: usize, size: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(size);
        for off in (0..size).step_by(CHUNK) {
            let n = CHUNK.min(size - off);
            let r = self.kb.xfer(&Request::read(cmd, (base + off) as u16, n as u8))?;
            out.extend_from_slice(r.payload(n));
        }
        Ok(out)
    }

    pub fn write_block(&self, cmd: Command, data: &[u8]) -> Result<()> {
        self.write_at(cmd, 0, data)
    }

    /// Write `data` starting at `base`, in CHUNK-sized transfers (as FUN_0047a4b0 does).
    pub fn write_at(&self, cmd: Command, base: usize, data: &[u8]) -> Result<()> {
        for (i, chunk) in data.chunks(CHUNK).enumerate() {
            self.kb.xfer(&Request::new(cmd, (base + i * CHUNK) as u16, chunk))?;
        }
        Ok(())
    }

    /// Current profile and its lighting record (FUN_00490440).
    pub fn read_light(&self) -> Result<(u8, LightRecord)> {
        let p = self.read_at(Command::LightRead, 0, 1)?[0];
        let rec = self.read_at(Command::LightRead, p as usize * RECORD_LEN, RECORD_LEN)?;
        let mut rec = LightRecord::from_bytes(&rec).context("short lighting record")?;
        rec.0[0] = p; // FUN_00490440 overwrites byte 0 with the profile number
        Ok((p, rec))
    }

    /// Write a profile's full lighting record back (FUN_004920f0).
    pub fn write_light(&self, profile: u8, rec: &LightRecord) -> Result<()> {
        self.kb.link_ready()?;
        self.write_at(Command::LightWrite, profile as usize * RECORD_LEN, &rec.0)
    }

    pub fn info(&self) -> Result<Vec<u8>> {
        self.read_block(Command::Info, INFO_LEN as usize)
    }

    /// info[5] = number of keymap slots; each slot is 3 bytes.
    pub fn keymap_len(&self) -> Result<usize> {
        let info = self.info()?;
        if info[0..2] != [0xAA, 0x55] {
            bail!("unexpected info header {:02x?}", &info[0..2]);
        }
        Ok(info[5] as usize * 3)
    }

    pub fn read_default_keymap(&self) -> Result<Vec<u8>> {
        let n = self.keymap_len()?;
        self.read_block(Command::DefaultKeymapRead, n)
    }

    /// 0x1B: one byte per keymap slot = that slot's LED index (FUN_00479ca0 reads
    /// keymap_len / 3 bytes; FUN_004925a0 uses it to place per-key colours).
    pub fn read_slot_table(&self) -> Result<Vec<u8>> {
        let n = self.keymap_len()? / 3;
        self.read_block(Command::SlotTableRead, n)
    }

    /// 0x0B: per-key colour table, `[R,G,B]` per LED index, at `page * 0x200`
    /// (FUN_0049e870 → FUN_00479f50; page = lighting record byte 0x19).
    pub fn write_per_key(&self, page: u8, table: &[u8]) -> Result<()> {
        let n = self.keymap_len()?;
        if table.len() != n {
            bail!("per-key table is {} bytes, keyboard expects {n}", table.len());
        }
        self.kb.link_ready()?;
        self.write_at(Command::PerKeyRgbWrite, page as usize * 0x200, table)
    }

    pub fn write_keymap(&self, data: &[u8]) -> Result<()> {
        let n = self.keymap_len()?;
        if data.len() != n {
            bail!("keymap is {} bytes, keyboard expects {n}", data.len());
        }
        self.kb.link_ready()?;
        self.write_block(Command::KeymapWrite, data)
    }
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let _ = self.kb.link_ready();
        thread::sleep(Duration::from_millis(10));
        let _ = self.kb.xfer(&Request::new(Command::End, 0, &[]));
    }
}
