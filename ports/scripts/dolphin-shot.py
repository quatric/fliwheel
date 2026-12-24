# Felk Dolphin script: at set emulated video frames, save the app's own frame
# buffer (read from guest memory) as PPM. Works headless with the Null video
# backend, where nothing is rendered.
import os

from dolphin import event, memory, registers

OUT = os.environ["FLIWHEEL_SHOTS"]
LOG = int(os.environ["FLIWHEEL_LOG_ADDR"], 16)
SCREEN = int(os.environ["FLIWHEEL_SCREEN_ADDR"], 16)
W, H = 320, 240
WANTED = {60, 300, 900, 1800, 3600, 7200}
log = open(OUT + "/vi.log", "w")
n = 0
while True:
    await event.frameadvance()
    n += 1
    if n % 60 == 0:
        text = bytearray()
        while len(text) < 4096:
            b = memory.read_u8(LOG + len(text))
            if not b:
                break
            text.append(b)
        with open(OUT + "/app.log", "wb") as f:
            f.write(text)
        # A call stack from the back chain, for when the app stops responding.
        sp, stack = registers.read_gpr(1), []
        while 0x80000000 <= sp < 0x93400000 and len(stack) < 24:
            sp = memory.read_u32(sp)
            if not 0x80000000 <= sp < 0x93400000:
                break
            stack.append("%08x" % memory.read_u32(sp + 4))
        print("vi", n, *stack, file=log, flush=True)
    if n in WANTED:
        rgb = bytearray()
        for i in range(W * H):
            c = memory.read_u32(SCREEN + i * 4)
            rgb += bytes((c >> 16 & 255, c >> 8 & 255, c & 255))
        with open("%s/f%05d.ppm" % (OUT, n), "wb") as f:
            f.write(b"P6\n%d %d\n255\n" % (W, H) + rgb)
