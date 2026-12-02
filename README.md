# nuphy-field75-cli

macOS CLI to configure the NuPhy Field75 keyboard, built by reverse engineering
NuPhy's Windows-only "Field Console" utility (v1.0.1).

## Build
```
cargo install --path .   # installs ~/.cargo/bin/nuphy75 (rerun after pulling changes)
```
Run it from a terminal that has **Input Monitoring** permission (System Settings → Privacy & Security).

## Usage
```
nuphy75 info
nuphy75 keymap [--default] [--list]
nuphy75 remap Caps --to Esc        # or --slot N; --dry-run to preview
nuphy75 reset                      # write the factory keymap back
nuphy75 backup FILE.json / restore FILE.json
nuphy75 light [--raw]              # current profile: effect, brightness, speed, colour
nuphy75 light --color ff0000       # also --mode NAME, --brightness 0-4, --speed 0-4, --dry-run
nuphy75 light --modes              # list effect names
nuphy75 rgb Esc=ff0000 W=00ff00    # per-key colours; --all RRGGBB, --clear, --map, --dry-run
nuphy75 macro set copy "LCtrl+C"   # steps: KEY, MOD+KEY, down:KEY, up:KEY, mouse-left, 50ms (cable only)
nuphy75 macro bind F12 copy        # --play normal|release-stop|press|release-now|N
nuphy75 macro bind F12 --index 2   # bind a macro already on the keyboard (e.g. from Field Console)
nuphy75 macro unbind F12 / macro list / macro rm copy
```
**Writes replace everything.** The keyboard can't report its keymap or macros, so a keymap
write is built from the factory map plus what nuphy75 wrote before, and a macro write replaces
every macro. Remaps and macros made in Field Console are lost; the first such write needs `--force`.
The keyboard has no command to read back its active keymap, so nuphy75 keeps the last map it
wrote in `~/.nuphy75/active-keymap.json` (older versions in `~/.nuphy75/backups/`).

Protocol notes: `docs/protocol.md`. Investigation log: `docs/findings.md`.
Python probes used during reverse engineering: `tools/py/`.
