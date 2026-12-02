//! nuphy75 — configure a NuPhy Field75 keyboard from macOS.

mod device;
mod keys;
mod packet;

use std::{fs, path::PathBuf, time::SystemTime};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

use device::Field75;
use keys::{Slot, ROWS};
use packet::hex;

#[derive(Parser)]
#[command(name = "nuphy75", version, about = "Configure a NuPhy Field75 from macOS")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Read device info
    Info,
    /// Show the keymap
    Keymap {
        /// Show the Fn-layer block instead of the base layer
        #[arg(long = "fn")]
        fn_layer: bool,
        /// One slot per line with raw bytes
        #[arg(long)]
        list: bool,
    },
    /// Save info and keymaps to a JSON file
    Backup { file: PathBuf },
    /// Remap one key (writes to the keyboard; backs up first)
    Remap {
        /// Current key name, e.g. Caps (or use --slot)
        key: Option<String>,
        /// New key: Esc, LCtrl, LCtrl+C, Mute, ...
        #[arg(long)]
        to: String,
        /// Slot index from `keymap --list`
        #[arg(long)]
        slot: Option<usize>,
        /// Show what would change without writing
        #[arg(long)]
        dry_run: bool,
    },
    /// Write the keymap from a backup file
    Restore { file: PathBuf },
}

#[derive(Serialize, Deserialize)]
struct Backup {
    #[serde(default)]
    info: String,
    keymap: String,
    #[serde(default)]
    fnmap: String,
}

fn from_hex(s: &str) -> Result<Vec<u8>> {
    let s: String = s.split_whitespace().collect();
    if s.len() % 2 != 0 {
        bail!("odd-length hex");
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).context("bad hex"))
        .collect()
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn print_grid(slots: &[Slot]) {
    let cols = slots.len().div_ceil(ROWS);
    for row in 0..ROWS {
        let line: Vec<String> = (0..cols)
            .filter_map(|c| slots.get(c * ROWS + row))
            .filter(|s| !matches!(s, Slot::Absent))
            .map(|s| format!("{:>8}", truncate(&s.to_string(), 8)))
            .collect();
        println!("{}", line.join(""));
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn backup_dir() -> Result<PathBuf> {
    let d = dirs_home()?.join(".nuphy75").join("backups");
    fs::create_dir_all(&d)?;
    Ok(d)
}

fn dirs_home() -> Result<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).context("HOME not set")
}

fn timestamp() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let kb = Field75::open()?;
    let s = kb.session()?;
    match cli.cmd {
        Cmd::Info => {
            let info = s.info()?;
            println!("raw:          {}", hex(&info));
            println!("keymap slots: {}", info[5]);
        }
        Cmd::Keymap { fn_layer, list } => {
            let raw = if fn_layer { s.read_fnmap()? } else { s.read_keymap()? };
            let slots = keys::slots(&raw);
            if list {
                for (i, slot) in slots.iter().enumerate().filter(|(_, s)| s.is_present()) {
                    println!(
                        "{i:3}  col {:2} row {}  {}  {slot}",
                        i / ROWS,
                        i % ROWS,
                        hex(&slot.encode())
                    );
                }
            } else if slots.iter().all(|s| !s.is_present()) {
                println!("(empty)");
            } else {
                print_grid(&slots);
            }
        }
        Cmd::Backup { file } => {
            let b = Backup {
                info: to_hex(&s.info()?),
                keymap: to_hex(&s.read_keymap()?),
                fnmap: to_hex(&s.read_fnmap()?),
            };
            fs::write(&file, serde_json::to_string_pretty(&b)?)?;
            println!("saved to {}", file.display());
        }
        Cmd::Remap { key, to, slot, dry_run } => {
            let new = Slot::parse(&to).map_err(anyhow::Error::msg)?;
            let raw = s.read_keymap()?;
            let mut slots = keys::slots(&raw);
            let idx = match (slot, key) {
                (Some(i), _) => i,
                (None, Some(k)) => {
                    let m: Vec<usize> = slots
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.is_present() && s.to_string().eq_ignore_ascii_case(&k))
                        .map(|(i, _)| i)
                        .collect();
                    match m.as_slice() {
                        [i] => *i,
                        _ => bail!("'{k}' matches slots {m:?}; use --slot"),
                    }
                }
                (None, None) => bail!("give a key name or --slot"),
            };
            let old = *slots.get(idx).context("slot out of range")?;
            if !old.is_present() {
                bail!("slot {idx} has no key");
            }
            println!("slot {idx}: {old} -> {new}");
            if dry_run {
                return Ok(());
            }
            let bfile = backup_dir()?.join(format!("keymap-{}.json", timestamp()));
            let b = Backup { info: String::new(), keymap: to_hex(&raw), fnmap: String::new() };
            fs::write(&bfile, serde_json::to_string(&b)?)?;
            println!("backup: {}", bfile.display());
            slots[idx] = new;
            let encoded = keys::encode_all(&slots);
            s.write_keymap(&encoded)?;
            drop(s); // END: firmware applies the write
            let after = kb.session()?.read_keymap()?;
            if after != encoded {
                bail!("verify failed: keyboard did not keep the change (restore from the backup)");
            }
            println!("done");
        }
        Cmd::Restore { file } => {
            let b: Backup = serde_json::from_str(&fs::read_to_string(&file)?)?;
            let km = from_hex(&b.keymap)?;
            s.write_keymap(&km)?;
            drop(s);
            if kb.session()?.read_keymap()? != km {
                bail!("verify failed after restore");
            }
            println!("restored");
        }
    }
    Ok(())
}
