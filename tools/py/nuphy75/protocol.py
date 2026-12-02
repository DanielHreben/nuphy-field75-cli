"""NuPhy Field75 HID config protocol (see docs/protocol.md)."""
import ctypes
import time

import hid

VID, PID = 0x05AC, 0x024F
USAGE_PAGE, USAGE = 0xFF1C, 0x92
REPORT_ID = 0x04

CMD_BEGIN = 0x01
CMD_END = 0x02
CMD_INFO = 0x03
CMD_KEYMAP_READ = 0x07
CMD_KEYMAP_WRITE = 0x09
CMD_FNMAP_READ = 0x1B

INFO_SIZE = 0x22
# 24 works over the 2.4 GHz receiver; 56-byte chunks come back misaligned there.
CHUNK = 24


class DeviceError(RuntimeError):
    pass


def packet(cmd, length=0, offset=0, payload=b""):
    buf = bytearray(64)
    buf[0] = REPORT_ID
    buf[3] = cmd
    buf[4] = length
    buf[5] = offset & 0xFF
    buf[6] = (offset >> 8) & 0xFF
    buf[8:8 + len(payload)] = payload
    csum = sum(buf[3:64]) & 0xFFFF
    buf[1] = csum & 0xFF
    buf[2] = csum >> 8
    return bytes(buf)


class Field75:
    def __init__(self):
        paths = [d["path"] for d in hid.enumerate(VID, PID)
                 if d["usage_page"] == USAGE_PAGE and d["usage"] == USAGE]
        if not paths:
            raise DeviceError("NuPhy Field75 config interface not found")
        # hidapi seizes devices by default on macOS, which fails on a keyboard in use.
        ctypes.CDLL(hid.__file__).hid_darwin_set_open_exclusive(0)
        self.dev = hid.device()
        try:
            self.dev.open_path(paths[0])
        except OSError as e:
            raise DeviceError(
                "cannot open keyboard config interface; grant Input Monitoring to "
                "your terminal (System Settings > Privacy & Security)") from e

    def close(self):
        self.dev.close()

    def __enter__(self):
        self.xfer(packet(CMD_BEGIN))
        return self

    def __exit__(self, *exc):
        try:
            time.sleep(0.01)
            self.xfer(packet(CMD_END))
        finally:
            self.close()

    def xfer(self, pkt, timeout_ms=1000):
        self.dev.write(pkt)
        r = bytes(self.dev.read(64, timeout_ms))
        if len(r) < 8 or r[3] != pkt[3]:
            raise DeviceError(f"no/unexpected reply to cmd {pkt[3]:#04x}: {r[:8].hex(' ')}")
        if r[7] in (0xFF, 0xFE):
            raise DeviceError(f"device error {r[7]:#04x} for cmd {pkt[3]:#04x}")
        return r

    def read_block(self, cmd, size):
        out = bytearray()
        for off in range(0, size, CHUNK):
            n = min(CHUNK, size - off)
            r = self.xfer(packet(cmd, length=n, offset=off))
            out += r[8:8 + n]
        return bytes(out)

    def write_block(self, cmd, data):
        for off in range(0, len(data), CHUNK):
            chunk = data[off:off + CHUNK]
            self.xfer(packet(cmd, length=len(chunk), offset=off, payload=chunk))

    def info(self):
        return self.read_block(CMD_INFO, INFO_SIZE)

    def keymap_size(self, info=None):
        info = info or self.info()
        return info[5] * 3

    def read_keymap(self):
        return self.read_block(CMD_KEYMAP_READ, self.keymap_size())

    def read_fnmap(self):
        return self.read_block(CMD_FNMAP_READ, self.keymap_size())

    def write_keymap(self, data):
        if len(data) != self.keymap_size():
            raise DeviceError("keymap size mismatch")
        self.write_block(CMD_KEYMAP_WRITE, data)
