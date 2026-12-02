"""Read-only probe: replay the Field Console startup handshake (0x01, 0x03, 0x02).

Sends no settings. 0x03 reads the 34-byte device-info block.
"""
import ctypes
import sys
import time

import hid

VID, PID = 0x05AC, 0x024F
USAGE_PAGE, USAGE = 0xFF1C, 0x92
REPORT_ID = 0x04


def packet(cmd, length=0, offset=0, payload=b""):
    buf = bytearray(64)
    buf[0] = REPORT_ID
    buf[3] = cmd
    buf[4] = length
    buf[5] = offset & 0xFF
    buf[6] = offset >> 8
    buf[8:8 + len(payload)] = payload
    csum = sum(buf[3:64]) & 0xFFFF
    buf[1] = csum & 0xFF
    buf[2] = csum >> 8
    return bytes(buf)


def xfer(dev, pkt, timeout_ms=500):
    dev.write(pkt)
    reply = dev.read(64, timeout_ms)
    return bytes(reply)


def open_config():
    paths = [d["path"] for d in hid.enumerate(VID, PID)
             if d["usage_page"] == USAGE_PAGE and d["usage"] == USAGE]
    if not paths:
        sys.exit("config interface not found")
    # hidapi on macOS seizes devices by default; that fails on an in-use keyboard
    # (and would steal it from the OS). Open shared instead.
    ctypes.CDLL(hid.__file__).hid_darwin_set_open_exclusive(0)
    dev = hid.device()
    dev.open_path(paths[0])
    return dev


def main():
    dev = open_config()
    try:
        for name, pkt in [("begin 0x01", packet(0x01)),
                          ("info 0x03", packet(0x03, length=0x22)),
                          ("end 0x02", packet(0x02))]:
            if name.startswith("end"):
                time.sleep(0.01)
            r = xfer(dev, pkt)
            print(f"{name}: sent {pkt[:12].hex(' ')}")
            print(f"  reply ({len(r)}): {r.hex(' ')}")
    finally:
        dev.close()


if __name__ == "__main__":
    main()
