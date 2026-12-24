#include <stdio.h>
#include <stdlib.h>
#include "fliwheel.h"
int main(int argc, char **argv)
{
    char err[256];
    Fw *fw = fw_open(argv[1], err, sizeof(err));
    if (!fw) { printf("open failed: %s\n", err); return 1; }
    int state = 0;
    for (long i = 0; i < 4000 && state == 0 && fw_frame_count(fw) < 10; i++)
        state = fw_run(fw, 100000);
    uint32_t w, h;
    const uint32_t *p = fw_frame(fw, &w, &h);
    printf("state %d (%s), %u frames, %ux%u\n", state, fw_error(fw), fw_frame_count(fw), w, h);
    FILE *f = fopen(argv[2], "wb");
    fprintf(f, "P6\n%u %u\n255\n", w, h);
    for (uint32_t i = 0; i < w * h; i++) { fputc(p[i] >> 16, f); fputc(p[i] >> 8, f); fputc(p[i], f); }
    fclose(f);
    /* A DMA-only program has no runtime frames: check that it drew its bars. */
    return state == 0 && (p[120 * w + 300] & 0xffffff) == 0 && (p[120 * w + 100] & 0xffffff) == 0x00ffff ? 0 : 1;
}
