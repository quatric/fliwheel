# Felk Dolphin script: save the screen at set host frames, as PPM.
import os

from dolphin import event

OUT = os.environ["FLIWHEEL_SHOTS"]
open(OUT + "/started", "w").close()
n = 0
while True:
    (w, h, data) = await event.framedrawn()
    n += 1
    if n in (30, 200, 600, 1200, 2400):
        px = len(data) // (w * h)
        rgb = bytearray(w * h * 3)
        for c in range(3):
            rgb[c::3] = data[c::px]
        with open("%s/f%05d.ppm" % (OUT, n), "wb") as f:
            f.write(b"P6\n%d %d\n255\n" % (w, h))
            f.write(rgb)
