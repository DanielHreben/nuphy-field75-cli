"""Read-only probe: dump the blocks Field Console reads at startup (0x07, 0x1B)."""
import sys
import time

from probe_info import open_config, packet, xfer

CHUNK = 56  # 64-byte report minus 8-byte header


def read_block(dev, cmd, size):
    out = bytearray()
    for off in range(0, size, CHUNK):
        n = min(CHUNK, size - off)
        r = xfer(dev, packet(cmd, length=n, offset=off))
        if len(r) < 8 or r[3] != cmd or r[7] in (0xFF, 0xFE):
            raise RuntimeError(f"cmd {cmd:#x} off {off}: bad reply {r[:8].hex(' ')}")
        out += r[8:8 + n]
    return bytes(out)


def hexdump(b):
    for i in range(0, len(b), 16):
        print(f"  {i:04x}: {b[i:i+16].hex(' ')}")


def main():
    size = int(sys.argv[1]) if len(sys.argv) > 1 else 512
    dev = open_config()
    try:
        xfer(dev, packet(0x01))
        for cmd in (0x07, 0x1B):
            data = read_block(dev, cmd, size)
            print(f"block {cmd:#04x} ({len(data)} bytes):")
            hexdump(data)
        time.sleep(0.01)
        xfer(dev, packet(0x02))
    finally:
        dev.close()


if __name__ == "__main__":
    main()
