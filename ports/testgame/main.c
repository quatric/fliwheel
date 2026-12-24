/* fliwheel console-port self test: colour bars, a bouncing square and a
 * frame counter drawn as bits, written to the iPod's DMA framebuffer. */
typedef unsigned int u32;
#define FB ((volatile u32 *)0x14020000)

static const unsigned short bars[8] = { 0xffff, 0xffe0, 0x07ff, 0x07e0, 0xf81f, 0xf800, 0x001f, 0x0000 };

int main(void)
{
    int x = 10, y = 100, dx = 4, dy = 2;
    for (u32 frame = 0;; frame++) {
        for (int row = 0; row < 240; row++)
            for (int col = 0; col < 320; col += 2) {
                unsigned short c = bars[col / 40];
                if (row >= 200)
                    c = (frame >> (15 - col / 20) & 1) ? 0xffff : 0x2104;
                if (col >= x && col < x + 40 && row >= y && row < y + 40)
                    c = 0x8410;
                FB[(row * 320 + col) / 2] = c | (u32)c << 16;
            }
        x += dx;
        y += dy;
        if (x <= 0 || x >= 280) dx = -dx;
        if (y <= 0 || y >= 150) dy = -dy;
    }
}
