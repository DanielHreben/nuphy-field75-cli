# nuphy-field75-cli

A command-line tool to configure the **NuPhy Field75** keyboard: keymap, lighting,
per-key RGB and macros. It runs on macOS; Linux support is **experimental** (it builds and
passes tests, but hasn't been tried with a keyboard yet). NuPhy's own configuration app,
"Field Console", runs only on Windows. The protocol was worked out by statically reverse
engineering Field Console v1.0.1. Every write path follows what that app does, and each was
checked on a real keyboard on macOS.

> Not affiliated with or endorsed by NuPhy. Use at your own risk: this writes to your
> keyboard's configuration, and the keyboard can't report most of it back (see below).

## Install

### Homebrew (macOS; Linux experimental)

```bash
brew tap danielhreben/nuphy75 https://github.com/DanielHreben/nuphy-field75-cli
brew install danielhreben/nuphy75/nuphy75
```

Use the full name for the first install: Homebrew won't load formulae from a third-party
tap until you install one by name (or run `brew trust`). After that, `brew upgrade` picks up
new releases. The formula lives in this repo (`Formula/nuphy75.rb`) and is updated by each release.

### macOS

**Prebuilt binary** (universal: Apple Silicon and Intel, macOS 11+): download
`nuphy75-…-macos-universal.tar.gz` from [Releases](https://github.com/DanielHreben/nuphy-field75-cli/releases), then:

```bash
tar xzf nuphy75-v0.2.0-macos-universal.tar.gz
xattr -d com.apple.quarantine nuphy75-v0.2.0-macos-universal/nuphy75   # unsigned binary
sudo mv nuphy75-v0.2.0-macos-universal/nuphy75 /usr/local/bin/
```

**From source** (Rust 1.88+):

```bash
cargo install --git https://github.com/DanielHreben/nuphy-field75-cli
```

or from a checkout: `cargo install --path .`

The terminal you run it from needs **Input Monitoring** permission
(System Settings → Privacy & Security → Input Monitoring).

### Linux (experimental)

Download `nuphy75-…-linux-x86_64.tar.gz` (or `-aarch64`) from
[Releases](https://github.com/DanielHreben/nuphy-field75-cli/releases); the builds need glibc
2.35+ (Ubuntu 22.04 or newer). Or build from source, which needs `libudev-dev` and `pkg-config`.

Only root can open `/dev/hidraw*` by default. Install the udev rule from
[`contrib/70-nuphy-field75.rules`](contrib/70-nuphy-field75.rules) (also in the release
archive), then replug the keyboard or receiver:

```bash
sudo cp 70-nuphy-field75.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

The keyboard protocol is the same on both systems, but nothing has been checked on Linux
hardware yet. Start with the read-only commands (`info`, `light`, `keymap --default`) and
please open an issue with what you see.

- The keyboard reports Apple's USB vendor ID, so Linux's `hid-apple` driver may handle its
  typing keys (this can change how F-keys behave; see `hid_apple`'s `fnmode` option). It does
  not affect the config interface nuphy75 uses.
- `NextLayout` sends consumer code 0x29D, which Linux maps to `KEY_KBD_LAYOUT_NEXT`. Whether
  it switches layout depends on your desktop's keyboard shortcut settings.

Works over the 2.4 GHz receiver and over the USB cable; the tool detects which one is in use.
Bluetooth is not supported.

## Usage

```bash
nuphy75 info
nuphy75 keymap [--default] [--list]       # grid, or one slot per line with raw bytes
nuphy75 remap Caps --to Esc               # or --slot N; --dry-run to preview
nuphy75 remap G8 --to NextLayout          # switch macOS input source (acts like the Globe key)
nuphy75 reset                             # factory keymap
nuphy75 backup FILE.json / restore FILE.json

nuphy75 light [--raw]                     # current profile: effect, brightness, speed, colour
nuphy75 light --color ff0000              # also --mode NAME, --brightness 0-4, --speed 0-4
nuphy75 light --modes                     # list effects

nuphy75 rgb Esc=ff0000 W=00ff00           # per-key colours (cable only); --all, --clear, --map

nuphy75 macro set Safari "LGui+Space 300ms text:safari 200ms Enter"   # cable only
nuphy75 macro bind G1 Safari              # --play normal|release-stop|press|release-now|N
nuphy75 macro bind G2 --index 3           # bind a macro already on the keyboard
nuphy75 macro list / unbind KEY / rm NAME / push [FILE]
```

Most commands accept `--dry-run`.

**Macro steps:** `A`, `LCtrl+C` (press and release), `down:LShift`, `up:LShift`,
`text:word`, `mouse-left` (also right, middle, back, forward), and `50ms` (delay after the
previous event; the default is `--gap 10`).

**Key names:** as shown by `nuphy75 keymap --default`, for example `Esc`, `Caps`, `LGui`, `G1`–`G8`,
or `#SLOT`. Media keys: `Mute`, `Vol+`, `Vol-`, `Play`, `Next`, `Prev`, or `Media:0xNNN`.

## Things to know

- **Writes replace everything.** The keyboard has no command to read back its keymap or macros.
  A keymap write is built from the factory map plus what nuphy75 wrote before, so remaps and
  macro keys made in Field Console are lost. A macro write replaces every macro on the keyboard.
  The first write of each kind therefore needs `--force`.
- nuphy75 keeps what it wrote in `~/.config/nuphy75/` (active keymap, macros, per-key colours), with
  previous versions in `~/.config/nuphy75/backups/` (or `$XDG_CONFIG_HOME/nuphy75/`). A
  `~/.nuphy75/` folder from v0.1.0 is moved there automatically.
- **Per-key RGB and macro tables only take effect over the USB cable.** Through the receiver the
  keyboard acknowledges them but ignores them, so nuphy75 refuses. Keymap, lighting and
  macro-key bindings work over either link.

## How it was built

- `docs/protocol.md`: the packet format and every command, with the Field Console function each
  conclusion comes from, marked as observation, inference or unknown, plus hardware logs.
- `docs/findings.md`: how the app was unpacked and analysed.
- `tools/`: the Ghidra export script and the Python probes used along the way.

No NuPhy binaries or decompiled code are included.

## License

MIT
