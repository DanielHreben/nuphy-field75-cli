//! nuphy75 — configure a NuPhy Field75 keyboard from macOS (Linux: experimental).

mod device;
mod keys;
mod light;
mod macros;
mod packet;
mod rgb;

use std::{fs, path::PathBuf, time::SystemTime};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};

use device::Field75;
use keys::{ROWS, Slot};
use packet::hex;

#[derive(Parser)]
#[command(
    name = "nuphy75",
    version,
    about = "Configure a NuPhy Field75 keyboard (macOS; Linux experimental)"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Read device info
    Info,
    /// Show the active keymap (as last written by this tool), or the factory map
    Keymap {
        /// Show the factory keymap stored in the keyboard
        #[arg(long)]
        default: bool,
        /// One slot per line with raw bytes
        #[arg(long)]
        list: bool,
    },
    /// Save info, factory map, slot table and active map to a JSON file
    Backup { file: PathBuf },
    /// Remap one key (writes the full keymap to the keyboard)
    Remap {
        /// Current key name, e.g. Caps (or use --slot)
        key: Option<String>,
        /// New key: Esc, LCtrl, LCtrl+C, Mute, ...
        #[arg(long)]
        to: String,
        /// Slot index from `keymap --list`
        #[arg(long)]
        slot: Option<usize>,
        /// Write even though this tool has never written the keymap
        #[arg(long)]
        force: bool,
        /// Show what would change without writing
        #[arg(long)]
        dry_run: bool,
    },
    /// Write the keymap from a backup file and make it the active map
    Restore { file: PathBuf },
    /// Write the factory keymap back to the keyboard
    Reset,
    /// Show the current profile's lighting; with options, change it
    Light {
        /// Effect name or number (see --modes)
        #[arg(long)]
        mode: Option<String>,
        /// 0..=4
        #[arg(long)]
        brightness: Option<u8>,
        /// 0..=4
        #[arg(long)]
        speed: Option<u8>,
        /// Single colour as RRGGBB (turns multicolour off)
        #[arg(long)]
        color: Option<String>,
        /// List the effect names
        #[arg(long)]
        modes: bool,
        /// Also print the raw 30-byte record
        #[arg(long)]
        raw: bool,
        /// Show what would change without writing
        #[arg(long)]
        dry_run: bool,
    },
    /// Set per-key colours (switches lighting to the "custom" effect)
    Rgb {
        /// KEY=RRGGBB pairs, e.g. Esc=ff0000 W=00ff00 (KEY as in `keymap --default`, or #SLOT)
        set: Vec<String>,
        /// Give every key this colour first
        #[arg(long)]
        all: Option<String>,
        /// Start from black instead of the colours saved last time
        #[arg(long)]
        clear: bool,
        /// Print each key's slot and LED index, then exit
        #[arg(long)]
        map: bool,
        /// Show what would be written without writing
        #[arg(long)]
        dry_run: bool,
    },
    /// Keyboard macros (kept in ~/.config/nuphy75/macros.json; the keyboard can't report them)
    Macro {
        #[command(subcommand)]
        op: MacroOp,
    },
}

#[derive(Subcommand)]
enum MacroOp {
    /// List saved macros and the keys bound to them
    List,
    /// Add or replace a macro and write the macro table
    Set {
        name: String,
        /// Steps, e.g. "LCtrl+C 50ms LCtrl+V", "down:LShift H I up:LShift", "mouse-left"
        steps: String,
        /// Delay after each event in ms, unless a step sets it
        #[arg(long, default_value_t = 10)]
        gap: u16,
        /// Write even though this tool has never written macros: the table replaces
        /// every macro on the keyboard, including ones made in Field Console
        #[arg(long)]
        force: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Make a key play a macro (writes the keymap)
    Bind {
        /// Key name as in `keymap --default`, or #SLOT
        key: String,
        /// Macro name (from `macro list`)
        name: Option<String>,
        /// Macro number on the keyboard instead of a name, for macros written by
        /// Field Console (not checked: the keyboard can't list its macros)
        #[arg(long, conflicts_with = "name")]
        index: Option<u8>,
        /// normal, release-stop, press, release-now, or a repeat count 1..=255
        #[arg(long, default_value = "normal")]
        play: String,
        /// Write even though this tool has never written the keymap (see `macro bind --help`)
        #[arg(long)]
        force: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Give a key its factory function back (writes the keymap)
    Unbind {
        /// Key name as in `keymap --default`, or #SLOT
        key: String,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Write every macro in ~/.config/nuphy75/macros.json (or FILE) to the keyboard, in file order
    Push {
        /// A macros.json-format file to use (it becomes the saved list)
        file: Option<PathBuf>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Delete a macro; keys bound to it get their factory function back
    Rm {
        name: String,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Serialize, Deserialize, Clone)]
struct SavedMacro {
    name: String,
    steps: String,
    gap: u16,
}

/// The keyboard can't report its keymap, so a write is built from the factory map plus what
/// this tool wrote before. The first write would silently drop anything set up in Field
/// Console (macro keys, remaps), so it needs --force.
fn keymap_guard(force: bool) -> Result<()> {
    if !force && !state_file()?.exists() {
        bail!(
            "this replaces the whole keymap, and nuphy75 can't read what is on the keyboard now.\n\
             Keys set up in Field Console (remaps, macro keys) will go back to factory.\n\
             Re-run with --force if that is fine."
        );
    }
    Ok(())
}

/// Same for the macro table: writing it replaces every macro on the keyboard.
fn macro_guard(force: bool) -> Result<()> {
    if !force && !macros_file()?.exists() {
        bail!(
            "this replaces every macro on the keyboard, and nuphy75 can't read them first.\n\
             Macros made in Field Console will be lost. Re-run with --force if that is fine."
        );
    }
    Ok(())
}

fn macros_file() -> Result<PathBuf> {
    Ok(state_file()?.with_file_name("macros.json"))
}

fn load_macros() -> Result<Vec<SavedMacro>> {
    let f = macros_file()?;
    if !f.exists() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_str(&fs::read_to_string(f)?)?)
}

fn save_macros(m: &[SavedMacro]) -> Result<()> {
    let f = macros_file()?;
    if f.exists() {
        fs::copy(
            &f,
            backup_dir()?.join(format!("macros-{}.json", timestamp())),
        )?;
    }
    fs::write(f, serde_json::to_string_pretty(m)?)?;
    Ok(())
}

fn macro_table(m: &[SavedMacro]) -> Result<Vec<u8>> {
    let ev = m
        .iter()
        .map(|x| {
            macros::parse(&x.steps, x.gap).map_err(|e| anyhow::anyhow!("macro '{}': {e}", x.name))
        })
        .collect::<Result<Vec<_>>>()?;
    macros::encode(&ev).map_err(anyhow::Error::msg)
}

fn macro_index(m: &[SavedMacro], name: &str) -> Result<usize> {
    m.iter()
        .position(|x| x.name == name)
        .with_context(|| format!("no macro named '{name}' (see `macro list`)"))
}

#[derive(Serialize, Deserialize, Default)]
struct Backup {
    #[serde(default)]
    info: String,
    /// The active keymap (what was last written to the keyboard).
    keymap: String,
    #[serde(default)]
    default_keymap: String,
    #[serde(default)]
    slot_table: String,
}

/// The keyboard cannot report its active keymap, so the last written one is kept here.
fn state_file() -> Result<PathBuf> {
    Ok(state_dir()?.join("active-keymap.json"))
}

fn load_state(len: usize) -> Result<Option<Vec<u8>>> {
    let f = state_file()?;
    if !f.exists() {
        return Ok(None);
    }
    let b: Backup = serde_json::from_str(&fs::read_to_string(&f)?)?;
    let km = from_hex(&b.keymap)?;
    Ok((km.len() == len).then_some(km))
}

fn save_state(km: &[u8]) -> Result<()> {
    let f = state_file()?;
    if f.exists() {
        let old = backup_dir()?.join(format!("active-keymap-{}.json", timestamp()));
        fs::copy(&f, old)?;
    }
    let b = Backup {
        keymap: to_hex(km),
        ..Default::default()
    };
    fs::write(f, serde_json::to_string_pretty(&b)?)?;
    Ok(())
}

/// Active keymap: the saved one if present, else the factory map from the keyboard.
fn active_keymap(s: &device::Session) -> Result<(Vec<u8>, bool)> {
    let default = s.read_default_keymap()?;
    match load_state(default.len())? {
        Some(km) => Ok((km, true)),
        None => Ok((default, false)),
    }
}

fn from_hex(s: &str) -> Result<Vec<u8>> {
    let s: String = s.split_whitespace().collect();
    if !s.len().is_multiple_of(2) {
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

/// Find the slot whose key is named `k` (case-insensitive), or `#N` for slot N.
fn find_slot(slots: &[Slot], k: &str) -> Result<usize> {
    if let Some(n) = k.strip_prefix('#') {
        return n.parse().context("bad slot number");
    }
    let m: Vec<usize> = slots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.is_present() && s.to_string().eq_ignore_ascii_case(k))
        .map(|(i, _)| i)
        .collect();
    match m.as_slice() {
        [i] => Ok(*i),
        [] => bail!("no key named '{k}' (see `keymap --list`)"),
        _ => bail!("'{k}' matches slots {m:?}; use #SLOT"),
    }
}

/// LED index per keymap slot. The keyboard reports it (0x1B) over the USB cable but returns
/// zeros through the 2.4 GHz receiver, so keep the last good copy, else use the table read
/// from a Field75 over the cable on 2026-12-02.
fn led_table(s: &device::Session) -> Result<Vec<u8>> {
    let f = state_file()?.with_file_name("led-table.hex");
    let t = s.read_slot_table()?;
    if t.iter().any(|&b| b != 0) {
        fs::write(&f, to_hex(&t))?;
        return Ok(t);
    }
    if f.exists() {
        eprintln!(
            "(LED table not available over the receiver; using {})",
            f.display()
        );
        return from_hex(&fs::read_to_string(&f)?);
    }
    eprintln!("(LED table not available over the receiver; using the built-in Field75 table)");
    from_hex(include_str!("../tests/fixtures/led-table-2026-12-02.hex"))
}

fn rgb_state_file() -> Result<PathBuf> {
    Ok(state_file()?.with_file_name("per-key-rgb.json"))
}

fn load_rgb() -> Result<rgb::SlotColours> {
    let f = rgb_state_file()?;
    if !f.exists() {
        return Ok(Default::default());
    }
    let m: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&fs::read_to_string(f)?)?;
    m.iter()
        .map(|(k, v)| Ok((k.parse()?, light::parse_rgb(v).map_err(anyhow::Error::msg)?)))
        .collect()
}

fn save_rgb(c: &rgb::SlotColours) -> Result<()> {
    let m: std::collections::BTreeMap<String, String> =
        c.iter().map(|(k, v)| (k.to_string(), to_hex(v))).collect();
    fs::write(rgb_state_file()?, serde_json::to_string_pretty(&m)?)?;
    Ok(())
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
    let d = state_dir()?.join("backups");
    fs::create_dir_all(&d)?;
    Ok(d)
}

/// `$XDG_CONFIG_HOME/nuphy75`, else `~/.config/nuphy75`. A `~/.nuphy75` left by
/// v0.1.0 is moved there on first use.
fn state_dir() -> Result<PathBuf> {
    state_dir_in(
        &dirs_home()?,
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
    )
}

fn state_dir_in(home: &std::path::Path, xdg: Option<PathBuf>) -> Result<PathBuf> {
    let base = xdg
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let d = base.join("nuphy75");
    let old = home.join(".nuphy75");
    if !d.exists() && old.is_dir() {
        fs::create_dir_all(&base)?;
        fs::rename(&old, &d)
            .with_context(|| format!("moving {} to {}", old.display(), d.display()))?;
        eprintln!("(moved {} to {})", old.display(), d.display());
    }
    fs::create_dir_all(&d)?;
    Ok(d)
}

fn dirs_home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("HOME not set")
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if let Cmd::Light { modes: true, .. } = cli.cmd {
        for (v, n, visible) in light::MODES {
            println!(
                "{v:3}  {n}{}",
                if visible {
                    ""
                } else {
                    "  (hidden in Field Console)"
                }
            );
        }
        return Ok(());
    }
    let kb = Field75::open()?;
    let s = kb.session()?;
    match cli.cmd {
        Cmd::Info => {
            let info = s.info()?;
            println!("raw:          {}", hex(&info));
            println!("keymap slots: {}", info[5]);
        }
        Cmd::Keymap { default, list } => {
            let raw = if default {
                s.read_default_keymap()?
            } else {
                let (km, saved) = active_keymap(&s)?;
                if !saved {
                    eprintln!("(no keymap written by nuphy75 yet; showing the factory map)");
                }
                km
            };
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
            } else {
                print_grid(&slots);
            }
        }
        Cmd::Backup { file } => {
            let (km, _) = active_keymap(&s)?;
            let b = Backup {
                info: to_hex(&s.info()?),
                keymap: to_hex(&km),
                default_keymap: to_hex(&s.read_default_keymap()?),
                slot_table: to_hex(&s.read_slot_table()?),
            };
            fs::write(&file, serde_json::to_string_pretty(&b)?)?;
            println!("saved to {}", file.display());
        }
        Cmd::Remap {
            key,
            to,
            slot,
            force,
            dry_run,
        } => {
            let new = Slot::parse(&to).map_err(anyhow::Error::msg)?;
            let (raw, _) = active_keymap(&s)?;
            let mut slots = keys::slots(&raw);
            let idx = match (slot, key) {
                (Some(i), _) => i,
                (None, Some(k)) => find_slot(&slots, &k)?,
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
            keymap_guard(force)?;
            slots[idx] = new;
            let encoded = keys::encode_all(&slots);
            s.write_keymap(&encoded)?;
            save_state(&encoded)?;
            println!("written (the keyboard can't report its keymap; press the key to check)");
        }
        Cmd::Restore { file } => {
            let b: Backup = serde_json::from_str(&fs::read_to_string(&file)?)?;
            let km = from_hex(&b.keymap)?;
            s.write_keymap(&km)?;
            save_state(&km)?;
            println!("restored");
        }
        Cmd::Reset => {
            let km = s.read_default_keymap()?;
            s.write_keymap(&km)?;
            save_state(&km)?;
            println!("factory keymap written");
        }
        Cmd::Light {
            mode,
            brightness,
            speed,
            color,
            raw,
            dry_run,
            ..
        } => {
            let (profile, old) = s.read_light()?;
            println!("profile:    {profile}");
            println!("{old}");
            if raw {
                println!("raw:        {}", hex(&old.0));
            }
            if mode.is_none() && brightness.is_none() && speed.is_none() && color.is_none() {
                return Ok(());
            }
            let mut new = old.clone();
            let e = anyhow::Error::msg;
            if let Some(m) = mode {
                new.set_mode(light::parse_mode(&m).map_err(e)?).map_err(e)?;
            }
            if let Some(b) = brightness {
                new.set_brightness(b).map_err(e)?;
            }
            if let Some(v) = speed {
                new.set_speed(v).map_err(e)?;
            }
            if let Some(c) = color {
                new.set_rgb(light::parse_rgb(&c).map_err(e)?);
            }
            println!("-> new:\n{new}");
            if raw {
                println!("raw:        {}", hex(&new.0));
            }
            if dry_run || new == old {
                return Ok(());
            }
            let f = backup_dir()?.join(format!("light-p{profile}-{}.hex", timestamp()));
            fs::write(&f, to_hex(&old.0))?;
            s.write_light(profile, &new)?;
            println!("written (previous record saved to {})", f.display());
        }
        Cmd::Rgb {
            set,
            all,
            clear,
            map,
            dry_run,
        } => {
            let e = anyhow::Error::msg;
            let factory = s.read_default_keymap()?;
            let slots = keys::slots(&factory);
            let leds = led_table(&s)?;
            if map {
                for (i, k) in slots.iter().enumerate().filter(|(_, k)| k.is_present()) {
                    let led = leds.get(i).copied().unwrap_or(0xFF);
                    println!(
                        "{i:3}  {:10} LED {}",
                        k.to_string(),
                        if led == 0xFF {
                            "-".into()
                        } else {
                            led.to_string()
                        }
                    );
                }
                return Ok(());
            }
            let mut colours = if clear {
                Default::default()
            } else {
                load_rgb()?
            };
            if let Some(c) = all {
                let c = light::parse_rgb(&c).map_err(e)?;
                for (i, k) in slots.iter().enumerate() {
                    if k.is_present() && leds.get(i).is_some_and(|&l| l != 0xFF) {
                        colours.insert(i, c);
                    }
                }
            }
            for pair in &set {
                let (k, c) = pair.split_once('=').context("use KEY=RRGGBB")?;
                let i = find_slot(&slots, k)?;
                if leds.get(i).is_none_or(|&l| l == 0xFF) {
                    bail!("{k} (slot {i}) has no LED");
                }
                colours.insert(i, light::parse_rgb(c).map_err(e)?);
            }
            let table = rgb::build_table(&colours, &leds, factory.len());
            let (profile, rec) = s.read_light()?;
            let lit = colours.values().filter(|c| **c != [0, 0, 0]).count();
            println!(
                "{lit} keys lit; per-key page {}; effect now {}",
                rec.per_key_page(),
                light::mode_name(rec.mode())
            );
            if dry_run {
                println!("table: {}", hex(&table));
                return Ok(());
            }
            if s.wireless() {
                // Field Console sends 0x0B only in cable mode (FUN_0049e580 checks +0xec8);
                // through the receiver the keyboard acknowledges it but ignores it.
                bail!("per-key colours only take effect over the USB cable; plug it in and retry");
            }
            s.write_per_key(rec.per_key_page(), &table)?;
            save_rgb(&colours)?;
            if rec.mode() != light::MODE_CUSTOM {
                let f = backup_dir()?.join(format!("light-p{profile}-{}.hex", timestamp()));
                fs::write(&f, to_hex(&rec.0))?;
                let mut new = rec.clone();
                new.set_mode(light::MODE_CUSTOM).map_err(e)?;
                s.write_light(profile, &new)?;
                println!(
                    "effect set to custom (previous lighting saved to {})",
                    f.display()
                );
            }
            println!("written");
        }
        Cmd::Macro { op } => run_macro(&s, op)?,
    }
    Ok(())
}

/// Change one key in the keymap: `f` gets the key's factory slot and returns the new one.
fn set_key(
    s: &device::Session,
    key: &str,
    f: impl Fn(Slot) -> Slot,
    force: bool,
    dry_run: bool,
) -> Result<()> {
    let factory = keys::slots(&s.read_default_keymap()?);
    let idx = find_slot(&factory, key)?;
    if !factory.get(idx).is_some_and(|k| k.is_present()) {
        bail!("slot {idx} has no key");
    }
    let (raw, _) = active_keymap(s)?;
    let mut slots = keys::slots(&raw);
    let new = f(factory[idx]);
    let note = macros::Play::of_slot(new)
        .map(|(_, p)| format!(" ({p:?})"))
        .unwrap_or_default();
    println!(
        "slot {idx} ({}): {} -> {new}{note}",
        factory[idx], slots[idx]
    );
    if dry_run {
        return Ok(());
    }
    keymap_guard(force)?;
    slots[idx] = new;
    let encoded = keys::encode_all(&slots);
    s.write_keymap(&encoded)?;
    save_state(&encoded)?;
    println!("written");
    Ok(())
}

fn run_macro(s: &device::Session, op: MacroOp) -> Result<()> {
    let mut saved = load_macros()?;
    match op {
        MacroOp::List => {
            let (km, _) = active_keymap(s)?;
            let factory = keys::slots(&s.read_default_keymap()?);
            let bound: Vec<(usize, u8, macros::Play)> = keys::slots(&km)
                .iter()
                .enumerate()
                .filter_map(|(i, sl)| macros::Play::of_slot(*sl).map(|(m, p)| (i, m, p)))
                .collect();
            if saved.is_empty() {
                println!("no macros saved");
            }
            for (i, m) in saved.iter().enumerate() {
                let keys: Vec<String> = bound
                    .iter()
                    .filter(|(_, mi, _)| *mi as usize == i)
                    .map(|(sl, _, p)| format!("{} ({p:?})", factory[*sl]))
                    .collect();
                println!("{i:2}  {:12} {}", m.name, m.steps);
                println!(
                    "    events: {}",
                    macros::describe(&macros::parse(&m.steps, m.gap).map_err(anyhow::Error::msg)?)
                );
                if !keys.is_empty() {
                    println!("    keys:   {}", keys.join(", "));
                }
            }
        }
        MacroOp::Set {
            name,
            steps,
            gap,
            force,
            dry_run,
        } => {
            let new = SavedMacro {
                name: name.clone(),
                steps,
                gap,
            };
            match saved.iter().position(|x| x.name == name) {
                Some(i) => saved[i] = new,
                None => saved.push(new),
            }
            if saved.len() > u8::MAX as usize {
                bail!("too many macros");
            }
            let table = macro_table(&saved)?;
            let i = macro_index(&saved, &name)?;
            let ev = macros::parse(&saved[i].steps, gap).map_err(anyhow::Error::msg)?;
            println!("macro {i} '{name}': {}", macros::describe(&ev));
            println!("table: {} macros, {} bytes", saved.len(), table.len());
            if dry_run {
                println!("{}", hex(&table));
                return Ok(());
            }
            macro_guard(force)?;
            if s.wireless() {
                // 2026-12-03: through the receiver the keyboard acknowledged every 0x15 chunk
                // but kept its old macros (as with 0x0B per-key colours).
                bail!(
                    "macro tables don't take effect through the 2.4 GHz receiver; plug in the USB cable and retry"
                );
            }
            s.write_macros(&table)?;
            save_macros(&saved)?;
            println!("written; bind it with `nuphy75 macro bind KEY {name}`");
        }
        MacroOp::Bind {
            key,
            name,
            index,
            play,
            force,
            dry_run,
        } => {
            let i = match (name, index) {
                (Some(n), _) => macro_index(&saved, &n)? as u8,
                (None, Some(i)) => i,
                (None, None) => bail!("give a macro name or --index"),
            };
            let play = macros::Play::parse(&play).map_err(anyhow::Error::msg)?;
            set_key(s, &key, |_| play.slot(i), force, dry_run)?;
        }
        MacroOp::Push {
            file,
            force,
            dry_run,
        } => {
            if let Some(f) = &file {
                saved = serde_json::from_str(&fs::read_to_string(f)?)?;
            }
            if saved.is_empty() {
                bail!("no macros to write");
            }
            let table = macro_table(&saved)?;
            for (i, m) in saved.iter().enumerate() {
                println!("{i:2}  {:12} {}", m.name, m.steps);
            }
            println!("table: {} macros, {} bytes", saved.len(), table.len());
            if dry_run {
                println!("{}", hex(&table));
                return Ok(());
            }
            macro_guard(force)?;
            if s.wireless() {
                bail!(
                    "macro tables don't take effect through the 2.4 GHz receiver; plug in the USB cable and retry"
                );
            }
            s.write_macros(&table)?;
            if file.is_some() || !macros_file()?.exists() {
                save_macros(&saved)?;
            }
            println!("written");
        }
        MacroOp::Unbind {
            key,
            force,
            dry_run,
        } => {
            set_key(s, &key, |factory| factory, force, dry_run)?;
        }
        MacroOp::Rm {
            name,
            force,
            dry_run,
        } => {
            let r = macro_index(&saved, &name)? as u8;
            saved.remove(r as usize);
            let factory = keys::slots(&s.read_default_keymap()?);
            let (raw, _) = active_keymap(s)?;
            let mut slots = keys::slots(&raw);
            let mut changed = false;
            // As FUN_00490e80 does: keys on a removed macro revert, later indices shift down.
            for (i, sl) in slots.iter_mut().enumerate() {
                if let Some((m, p)) = macros::Play::of_slot(*sl) {
                    if m == r {
                        println!("slot {i}: unbound, back to {}", factory[i]);
                        *sl = factory[i];
                        changed = true;
                    } else if m > r {
                        *sl = p.slot(m - 1);
                        changed = true;
                    }
                }
            }
            let table = macro_table(&saved)?;
            println!("table: {} macros, {} bytes", saved.len(), table.len());
            if dry_run {
                return Ok(());
            }
            macro_guard(force)?;
            if s.wireless() {
                bail!(
                    "macro tables don't take effect through the 2.4 GHz receiver; plug in the USB cable and retry"
                );
            }
            if changed {
                keymap_guard(force)?;
            }
            s.write_macros(&table)?;
            save_macros(&saved)?;
            if changed {
                let encoded = keys::encode_all(&slots);
                s.write_keymap(&encoded)?;
                save_state(&encoded)?;
            }
            println!("removed '{name}'");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_dir_migrates_old_folder() {
        let home = std::env::temp_dir().join(format!("nuphy75-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".nuphy75/backups")).unwrap();
        fs::write(home.join(".nuphy75/macros.json"), "[]").unwrap();

        let d = state_dir_in(&home, None).unwrap();
        assert_eq!(d, home.join(".config/nuphy75"));
        assert!(d.join("macros.json").exists() && d.join("backups").is_dir());
        assert!(!home.join(".nuphy75").exists());

        // XDG_CONFIG_HOME wins when absolute; relative values are ignored.
        let x = home.join("xdg");
        assert_eq!(
            state_dir_in(&home, Some(x.clone())).unwrap(),
            x.join("nuphy75")
        );
        assert_eq!(state_dir_in(&home, Some("rel".into())).unwrap(), d);
        fs::remove_dir_all(&home).unwrap();
    }
}
