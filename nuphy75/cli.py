"""nuphy75 — configure a NuPhy Field75 from macOS."""
import argparse
import json
import sys
import time
from pathlib import Path

from . import keys
from .protocol import DeviceError, Field75


def cmd_info(args):
    with Field75() as kb:
        info = kb.info()
    print(f"raw:          {info.hex(' ')}")
    print(f"keymap slots: {info[5]}")


def cmd_keymap(args):
    with Field75() as kb:
        km = kb.read_fnmap() if args.fn_layer else kb.read_keymap()
    s = keys.slots(km)
    cols = (len(s) + keys.ROWS - 1) // keys.ROWS
    if args.list:
        for i, slot in enumerate(s):
            name = keys.decode(slot)
            if name is not None:
                print(f"{i:3d}  col {i // keys.ROWS:2d} row {i % keys.ROWS}  {slot.hex(' ')}  {name}")
        return
    for row in range(keys.ROWS):
        cells = []
        for col in range(cols):
            i = col * keys.ROWS + row
            name = keys.decode(s[i]) if i < len(s) else None
            if name is not None:
                cells.append(f"{name[:7]:>7}")
        print(" ".join(cells))


def cmd_backup(args):
    with Field75() as kb:
        info = kb.info()
        data = {"info": info.hex(), "keymap": kb.read_keymap().hex(),
                "fnmap": kb.read_fnmap().hex(),
                "saved": time.strftime("%Y-%m-%dT%H:%M:%S")}
    Path(args.file).write_text(json.dumps(data, indent=1))
    print(f"saved to {args.file}")


def _auto_backup(kb):
    d = Path.home() / ".nuphy75" / "backups"
    d.mkdir(parents=True, exist_ok=True)
    f = d / time.strftime("keymap-%Y%m%d-%H%M%S.json")
    f.write_text(json.dumps({"keymap": kb.read_keymap().hex()}))
    return f


def cmd_remap(args):
    new = keys.encode(args.to)
    with Field75() as kb:
        km = bytearray(kb.read_keymap())
        s = keys.slots(km)
        if args.slot is not None:
            idx = args.slot
        else:
            want = args.key.lower()
            matches = [i for i, sl in enumerate(s) if (keys.decode(sl) or "").lower() == want]
            if len(matches) != 1:
                sys.exit(f"'{args.key}' matches slots {matches}; use --slot")
            idx = matches[0]
        old = s[idx]
        if keys.decode(old) is None:
            sys.exit(f"slot {idx} has no key")
        print(f"slot {idx}: {keys.decode(old)} -> {keys.decode(new)}")
        if args.dry_run:
            return
        print(f"backup: {_auto_backup(kb)}")
        km[idx * 3:idx * 3 + 3] = new
        kb.write_keymap(bytes(km))
        if kb.read_keymap()[idx * 3:idx * 3 + 3] != new:
            sys.exit("verify failed: keyboard did not keep the change")
    print("done")


def cmd_restore(args):
    km = bytes.fromhex(json.loads(Path(args.file).read_text())["keymap"])
    with Field75() as kb:
        kb.write_keymap(km)
        ok = kb.read_keymap() == km
    print("restored" if ok else "verify failed")


def main(argv=None):
    p = argparse.ArgumentParser(prog="nuphy75", description=__doc__)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("info", help="read device info").set_defaults(fn=cmd_info)
    k = sub.add_parser("keymap", help="show the keymap")
    k.add_argument("--fn", dest="fn_layer", action="store_true",
                   help="show the Fn-layer block")
    k.add_argument("--list", action="store_true", help="one slot per line")
    k.set_defaults(fn=cmd_keymap)
    b = sub.add_parser("backup", help="save info+keymaps to a JSON file")
    b.add_argument("file")
    b.set_defaults(fn=cmd_backup)
    r = sub.add_parser("remap", help="remap one key (writes to the keyboard)")
    r.add_argument("key", nargs="?", help="current key name, e.g. Caps")
    r.add_argument("to", help="new key, e.g. Esc, LCtrl, LCtrl+C, Mute")
    r.add_argument("--slot", type=int, help="slot index (see keymap --list)")
    r.add_argument("--dry-run", action="store_true")
    r.set_defaults(fn=cmd_remap)
    rs = sub.add_parser("restore", help="write a keymap from a backup file")
    rs.add_argument("file")
    rs.set_defaults(fn=cmd_restore)
    args = p.parse_args(argv)
    if args.cmd == "remap" and args.key is None and args.slot is None:
        p.error("give a key name or --slot")
    try:
        args.fn(args)
    except DeviceError as e:
        sys.exit(f"error: {e}")


if __name__ == "__main__":
    main()
