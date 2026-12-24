"""Check that a screenshot of the self test shows its colour bars."""
import struct
import sys
import zlib


def read_png(path):
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    pos, idat = 8, b""
    while pos < len(data):
        size, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + size]
        if kind == b"IHDR":
            w, h, depth, colour = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and colour in (2, 6), "unexpected PNG format"
        elif kind == b"IDAT":
            idat += body
        pos += 12 + size
    bpp = 3 if colour == 2 else 4
    raw, stride = zlib.decompress(idat), w * bpp
    rows, before, at = [], bytearray(stride), 0
    for _ in range(h):
        kind, row = raw[at], bytearray(raw[at + 1:at + 1 + stride])
        at += 1 + stride
        for i in range(stride):
            a = row[i - bpp] if i >= bpp else 0
            b = before[i]
            c = before[i - bpp] if i >= bpp else 0
            if kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                row[i] = (row[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
            else:
                row[i] = (row[i] + (0, a, b, (a + b) // 2)[kind]) & 255
        rows.append(row)
        before = row
    return w, h, bpp, rows


w, h, bpp, rows = read_png(sys.argv[1])
# The middle of each bar, between the lowest the square goes (row 190 of 240)
# and the frame counter (row 200).
want = ["ffffff", "ffff00", "00ffff", "00ff00", "ff00ff", "ff0000", "0000ff", "000000"]
got = []
for bar in range(8):
    x = int((bar + 0.5) * w / 8)
    pixel = rows[h * 195 // 240][x * bpp:x * bpp + 3]
    got.append("".join("ff" if v > 200 else "00" if v < 55 else "%02x" % v for v in pixel))
if got != want:
    sys.exit("colour bars wrong: " + " ".join(got))
