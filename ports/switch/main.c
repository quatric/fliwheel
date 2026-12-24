/* Switch: libnx framebuffer and audout, libswitchinput controls (the touch
 * screen is the click wheel), libswitchupdate updates. */
#include <malloc.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#include <switch.h>

#include <input_switch.h>
#include <nxupdate.h>

#include "mixer.h"
#include "plat.h"

#ifndef FW_VERSION
#define FW_VERSION "0.1.0"
#endif
#ifndef FW_UPDATE_REPO
#define FW_UPDATE_REPO "fliwheel"
#endif

#define FB_W 1280
#define FB_H 720
#define SCALE 3
#define LEFT ((FB_W - UI_W * SCALE) / 2)

static Framebuffer fb;

void plat_log(const char *line) { printf("fliwheel: %s\n", line); }

bool plat_init(int argc, char **argv)
{
    socketInitializeDefault();
    nxlinkStdio();
    if (R_FAILED(framebufferCreate(&fb, nwindowGetDefault(), FB_W, FB_H, PIXEL_FORMAT_RGBA_8888, 2)))
        return false;
    framebufferMakeLinear(&fb);
    INPUT_Init();
    NXUPDATE_SetAppPath(argc > 0 ? argv[0] : NULL);
    return true;
}

void plat_exit(void)
{
    audoutStopAudioOut();
    audoutExit();
    INPUT_Shutdown();
    framebufferClose(&fb);
    socketExit();
}

bool plat_poll(PlatInput *in)
{
    static const struct { uint32_t pad; uint32_t app; } map[] = {
        { WPAD_BUTTON_UP, PB_UP }, { WPAD_BUTTON_DOWN, PB_DOWN },
        { WPAD_BUTTON_LEFT, PB_LEFT }, { WPAD_BUTTON_RIGHT, PB_RIGHT },
        { WPAD_BUTTON_A, PB_SELECT }, { WPAD_BUTTON_B, PB_MENU },
        { WPAD_BUTTON_MINUS, PB_WHEEL_CCW }, { WPAD_BUTTON_PLUS, PB_WHEEL_CW },
        { WPAD_BUTTON_HOME, PB_QUIT },
    };
    memset(in, 0, sizeof(*in));
    in->touch = -1;
    if (!appletMainLoop())
        return false;
    INPUT_Update();
    uint32_t held = INPUT_ButtonsHeld();
    for (unsigned i = 0; i < sizeof(map) / sizeof(map[0]); i++)
        if (held & map[i].pad)
            in->held |= map[i].app;
    float x = 0, y = 0;
    INPUT_Stick(INPUT_STICK_LEFT, &x, &y, NULL);
    in->stick_x = x;
    in->stick_y = y;

    /* The strip to the right of the picture is a click wheel. */
    int tx, ty;
    if (INPUT_Touch(&tx, &ty) && tx > LEFT + UI_W * SCALE) {
        float dx = tx - (FB_W - LEFT / 2.0f), dy = FB_H / 2.0f - ty;
        float a = atan2f(dx, dy);
        if (a < 0)
            a += 6.2831853f;
        in->touch = (int)(a * 256 / 6.2831853f) & 255;
    }
    return true;
}

void plat_present(const uint32_t *argb)
{
    uint32_t stride;
    uint32_t *out = framebufferBegin(&fb, &stride);
    stride /= 4;
    memset(out, 0, (size_t)stride * FB_H * 4);
    for (int y = 0; y < UI_H * SCALE; y++) {
        uint32_t *line = out + (size_t)y * stride + LEFT;
        const uint32_t *src = argb + (y / SCALE) * UI_W;
        for (int x = 0; x < UI_W * SCALE; x++) {
            uint32_t c = src[x / SCALE];
            line[x] = 0xff000000u | (c & 0x00ff00u) | (c >> 16 & 0xff) | (c & 0xff) << 16;
        }
    }
    framebufferEnd(&fb);
}

const char *plat_base_dir(void) { return "sdmc:/switch/fliwheel/"; }

uint64_t plat_millis(void) { return armTicksToNs(armGetSystemTick()) / 1000000; }

#define BLOCK 1024
#define BYTES 0x1000 /* BLOCK stereo frames, page aligned for audout */
static AudioOutBuffer buffers[3];
static int16_t pcm[3][BYTES / 2] __attribute__((aligned(0x1000)));
static Mutex audio_mutex;

static void queue(AudioOutBuffer *b)
{
    mixer_fill(b->buffer, BLOCK);
    armDCacheFlush(b->buffer, BYTES);
    audoutAppendAudioOutBuffer(b);
}

void plat_audio_start(void)
{
    mutexInit(&audio_mutex);
    if (R_FAILED(audoutInitialize()) || R_FAILED(audoutStartAudioOut()))
        return;
    for (int i = 0; i < 3; i++) {
        buffers[i] = (AudioOutBuffer){ .buffer = pcm[i], .buffer_size = BYTES, .data_size = BYTES };
        queue(&buffers[i]);
    }
}

void plat_audio_pump(void)
{
    AudioOutBuffer *done = NULL;
    u32 count = 0;
    while (R_SUCCEEDED(audoutGetReleasedAudioOutBuffer(&done, &count)) && count && done)
        queue(done);
}

void plat_audio_lock(void) { mutexLock(&audio_mutex); }
void plat_audio_unlock(void) { mutexUnlock(&audio_mutex); }

void plat_update_start(void) { NXUPDATE_Start("quatric", FW_UPDATE_REPO, FW_VERSION); }

const char *plat_update_notice(void)
{
    static char line[64];
    if (NXUPDATE_TakeNotice())
        snprintf(line, sizeof(line), "UPDATE AVAILABLE");
    return line[0] ? line : NULL;
}
