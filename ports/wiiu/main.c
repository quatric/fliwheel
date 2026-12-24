/* Wii U (Aroma): GodModeU's GX2 screen and AX sound, libwiiuinput controls,
 * libwiiuupdate updates. */
#include <coreinit/foreground.h>
#include <coreinit/mutex.h>
#include <coreinit/time.h>
#include <coreinit/title.h>
#include <proc_ui/procui.h>
#include <sysapp/launch.h>
#include <whb/log.h>
#include <whb/log_cafe.h>
#include <whb/log_udp.h>
#include <whb/proc.h>
#include <malloc.h>
#include <stdio.h>
#include <string.h>

#include <input_wiiu.h>
#include <wiiuupdate.h>

#include "asndlib.h"
#include "mixer.h"
#include "plat.h"
#include "screen.h"

#ifndef FW_VERSION
#define FW_VERSION "0.1.0"
#endif
#ifndef FW_UPDATE_REPO
#define FW_UPDATE_REPO "fliwheel"
#endif

static uint8_t yuy2[SCREEN_W * SCREEN_H * 2] __attribute__((aligned(64)));
static bool running = true;

static bool from_homebrew_launcher(void)
{
    uint64_t id = OSGetTitleID();
    return id == 0x0005000013374842ULL || id == 0x000500101004A000ULL ||
           id == 0x000500101004A100ULL || id == 0x000500101004A200ULL;
}

void plat_log(const char *line) { WHBLogPrintf("fliwheel: %s", line); }

bool plat_init(int argc, char **argv)
{
    OSEnableHomeButtonMenu(FALSE);
    WHBProcInit();
    if (from_homebrew_launcher())
        ProcUIClearCallbacks();
    WHBLogCafeInit();
    WHBLogUdpInit();
    INPUT_Init();
    if (!screen_init())
        return false;
    WIIUUPDATE_SetAppPath(argc > 0 ? argv[0] : NULL);
    return true;
}

void plat_exit(void)
{
    ASND_End();
    screen_shutdown();
    INPUT_Shutdown();
    WHBLogUdpDeinit();
    WHBLogCafeDeinit();
    if (running) {
        if (from_homebrew_launcher()) {
            WHBProcShutdown();
            return;
        }
        /* A title may only leave through the Wii U Menu, with ProcUI running. */
        SYSLaunchMenu();
        while (WHBProcIsRunning()) {
        }
    }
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
    running = WHBProcIsRunning();
    if (!running)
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
    return true;
}

static void to_yuv(uint32_t c, int *y, int *u, int *v)
{
    int r = c >> 16 & 255, g = c >> 8 & 255, b = c & 255;
    *y = (66 * r + 129 * g + 25 * b + 128) / 256 + 16;
    *u = (-38 * r - 74 * g + 112 * b + 128) / 256 + 128;
    *v = (112 * r - 94 * g - 18 * b + 128) / 256 + 128;
}

void plat_present(const uint32_t *argb)
{
    /* Twice the size, pillarboxed: each source pixel becomes one YUY2 pair. */
    static bool cleared;
    if (!cleared) {
        for (unsigned i = 0; i < sizeof(yuy2); i += 2) {
            yuy2[i] = 16;
            yuy2[i + 1] = 128;
        }
        cleared = true;
    }
    int left = (SCREEN_W - UI_W * 2) / 2 & ~1;
    for (int row = 0; row < UI_H; row++) {
        uint8_t *line = yuy2 + (row * 2 * SCREEN_W + left) * 2;
        for (int col = 0; col < UI_W; col++) {
            int y, u, v;
            to_yuv(argb[row * UI_W + col], &y, &u, &v);
            line[col * 4 + 0] = (uint8_t)y;
            line[col * 4 + 1] = (uint8_t)u;
            line[col * 4 + 2] = (uint8_t)y;
            line[col * 4 + 3] = (uint8_t)v;
        }
        memcpy(line + SCREEN_W * 2, line, UI_W * 4);
    }
    screen_show(yuy2);
    screen_vsync();
}

const char *plat_base_dir(void) { return "fs:/vol/external01/wiiu/apps/fliwheel/"; }

uint64_t plat_millis(void) { return OSTicksToMilliseconds(OSGetSystemTime()); }

#define BLOCK 1024
static int16_t blocks[2][BLOCK * 2] __attribute__((aligned(64)));
static int block_at;
static OSMutex audio_mutex;

static void on_voice(int32_t voice)
{
    mixer_fill(blocks[block_at], BLOCK);
    if (ASND_AddVoice(voice, blocks[block_at], sizeof(blocks[0])) == SND_OK)
        block_at ^= 1;
}

void plat_audio_start(void)
{
    OSInitMutex(&audio_mutex);
    ASND_Init();
    ASND_Pause(0);
    ASND_SetVoice(0, VOICE_STEREO_16BIT, AUDIO_RATE, 0, blocks[0], sizeof(blocks[0]), 255, 255, on_voice);
    block_at = 1;
}

void plat_audio_pump(void) {}
void plat_audio_lock(void) { OSLockMutex(&audio_mutex); }
void plat_audio_unlock(void) { OSUnlockMutex(&audio_mutex); }

void plat_update_start(void) { WIIUUPDATE_Start("quatric", FW_UPDATE_REPO, FW_VERSION); }

const char *plat_update_notice(void)
{
    static char line[64];
    if (WIIUUPDATE_TakeNotice())
        snprintf(line, sizeof(line), "UPDATE AVAILABLE");
    return line[0] ? line : NULL;
}
