/* 3DS: game on the top screen, the click wheel on the touch screen, ndsp
 * sound, lib3dsupdate updates. */
#include <3ds.h>
#include <fcntl.h>
#include <malloc.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#include <3dsupdate.h>

#include "mixer.h"
#include "plat.h"

#ifndef FW_VERSION
#define FW_VERSION "0.1.0"
#endif
#ifndef FW_UPDATE_REPO
#define FW_UPDATE_REPO "fliwheel"
#endif

u32 __stacksize__ = 256 * 1024;

#define WHEEL_X 160
#define WHEEL_Y 120

/* The app's log, on the SD card. It is also standard error, where Rust says why
 * it gave up (a panic, or running out of memory). */
static int log_fd = -1;

static void log_open(void)
{
    mkdir("sdmc:/3ds", 0777);
    mkdir("sdmc:/3ds/fliwheel", 0777);
    log_fd = open("sdmc:/3ds/fliwheel/log.txt", O_WRONLY | O_CREAT | O_TRUNC, 0666);
    if (log_fd >= 0)
        dup2(log_fd, 2);
}

void plat_log(const char *line)
{
    svcOutputDebugString(line, (s32)strlen(line));
    if (log_fd >= 0) {
        write(log_fd, line, strlen(line));
        write(log_fd, "\n", 1);
        fsync(log_fd);
    }
}

static void draw_wheel(void)
{
    u16 w, h;
    /* The bottom screen is 320x240, stored rotated: x * 240 + (239 - y). */
    u8 *fb = gfxGetFramebuffer(GFX_BOTTOM, GFX_LEFT, &h, &w);
    for (int x = 0; x < 320; x++)
        for (int y = 0; y < 240; y++) {
            int dx = x - WHEEL_X, dy = y - WHEEL_Y, d = dx * dx + dy * dy;
            u8 v = d < 40 * 40 ? 70 : d < 110 * 110 ? 160 : 20;
            u8 *p = fb + (x * 240 + 239 - y) * 3;
            p[0] = p[1] = p[2] = v;
        }
}

bool plat_init(int argc, char **argv)
{
    osSetSpeedupEnable(true); /* New 3DS: 804 MHz */
    gfxInitDefault();
    log_open();
    gfxSetDoubleBuffering(GFX_BOTTOM, false);
    draw_wheel();
    CTRUPDATE_SetAppPath(argc > 0 ? argv[0] : NULL);
    return true;
}

static bool have_dsp;

void plat_exit(void)
{
    if (have_dsp)
        ndspExit();
    gfxExit();
}

bool plat_poll(PlatInput *in)
{
    static const struct { u32 pad; uint32_t app; } map[] = {
        { KEY_DUP, PB_UP }, { KEY_DDOWN, PB_DOWN },
        { KEY_DLEFT, PB_LEFT }, { KEY_DRIGHT, PB_RIGHT },
        { KEY_A, PB_SELECT }, { KEY_B, PB_MENU },
        { KEY_L, PB_WHEEL_CCW }, { KEY_R, PB_WHEEL_CW },
        { KEY_START, PB_QUIT },
    };
    memset(in, 0, sizeof(*in));
    in->touch = -1;
    if (!aptMainLoop())
        return false;
    hidScanInput();
    u32 held = hidKeysHeld();
    for (unsigned i = 0; i < sizeof(map) / sizeof(map[0]); i++)
        if (held & map[i].pad)
            in->held |= map[i].app;
    circlePosition c;
    hidCircleRead(&c);
    in->stick_x = c.dx / 156.0f;
    in->stick_y = c.dy / 156.0f;
    if (held & KEY_TOUCH) {
        touchPosition t;
        hidTouchRead(&t);
        float dx = t.px - WHEEL_X, dy = WHEEL_Y - t.py, d = dx * dx + dy * dy;
        if (d < 40 * 40) {
            in->held |= PB_SELECT; /* the centre button */
        } else {
            float a = atan2f(dx, dy);
            if (a < 0)
                a += 6.2831853f;
            in->touch = (int)(a * 256 / 6.2831853f) & 255;
        }
    }
    return true;
}

void plat_present(const uint32_t *argb)
{
    u16 w, h;
    u8 *fb = gfxGetFramebuffer(GFX_TOP, GFX_LEFT, &h, &w);
    /* The top screen is 400x240, so the picture sits 40 pixels in. */
    for (int x = 0; x < UI_W; x++) {
        u8 *column = fb + (x + 40) * 240 * 3;
        for (int y = 0; y < UI_H; y++) {
            uint32_t c = argb[y * UI_W + x];
            u8 *p = column + (239 - y) * 3;
            p[0] = (u8)c;
            p[1] = (u8)(c >> 8);
            p[2] = (u8)(c >> 16);
        }
    }
    gfxFlushBuffers();
    gfxSwapBuffers();
    gspWaitForVBlank();
}

const char *plat_base_dir(void) { return "sdmc:/3ds/fliwheel/"; }

uint64_t plat_millis(void) { return osGetTime(); }

#define BLOCK 1024
static ndspWaveBuf waves[3];
static s16 *pcm;
static LightLock audio_mutex;

static void queue(ndspWaveBuf *b)
{
    mixer_fill(b->data_pcm16, BLOCK);
    DSP_FlushDataCache(b->data_pcm16, BLOCK * 4);
    ndspChnWaveBufAdd(0, b);
}

void plat_audio_start(void)
{
    LightLock_Init(&audio_mutex);
    /* ndsp needs the DSP firmware dumped to sdmc:/3ds/dspfirm.cdc. */
    if (R_FAILED(ndspInit()))
        return;
    have_dsp = true;
    pcm = linearAlloc(3 * BLOCK * 4);
    if (!pcm)
        return;
    ndspChnReset(0);
    ndspChnSetFormat(0, NDSP_FORMAT_STEREO_PCM16);
    ndspChnSetRate(0, AUDIO_RATE);
    for (int i = 0; i < 3; i++) {
        waves[i] = (ndspWaveBuf){ .data_pcm16 = pcm + i * BLOCK * 2, .nsamples = BLOCK };
        queue(&waves[i]);
    }
}

void plat_audio_pump(void)
{
    if (!pcm)
        return;
    for (int i = 0; i < 3; i++)
        if (waves[i].status == NDSP_WBUF_DONE)
            queue(&waves[i]);
}

void plat_audio_lock(void) { LightLock_Lock(&audio_mutex); }
void plat_audio_unlock(void) { LightLock_Unlock(&audio_mutex); }

void plat_update_start(void) { CTRUPDATE_Start("quatric", FW_UPDATE_REPO, FW_VERSION); }

const char *plat_update_notice(void)
{
    static char line[64];
    if (CTRUPDATE_TakeNotice())
        snprintf(line, sizeof(line), "UPDATE AVAILABLE");
    return line[0] ? line : NULL;
}
