/* Wii: GX video, AI DMA audio, libwiiinput controls, libwiiupdate updates. */
#include <fat.h>
#include <gccore.h>
#include <malloc.h>
#include <ogc/lwp_watchdog.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wiiuse/wpad.h>

#include <input_wii.h>
#include <wiiupdate.h>

#include "gpu.h"
#include "mixer.h"
#include "plat.h"

#ifndef FW_VERSION
#define FW_VERSION "0.1.0"
#endif
#ifndef FW_UPDATE_REPO
#define FW_UPDATE_REPO "fliwheel"
#endif

static GXRModeObj *mode;
static void *xfb[2];
static int back;
static uint8_t fifo[256 * 1024] ATTRIBUTE_ALIGN(32);
static uint16_t texels[UI_W * UI_H] ATTRIBUTE_ALIGN(32);
static GXTexObj texture;
static volatile bool powered_off;
static char base[256] = "sd:/apps/fliwheel/";

static void on_power(void) { powered_off = true; }
static void on_reset(void) { powered_off = true; }

/* The log, also kept in memory for test harnesses to read. */
char fw_logbuf[4096];
static size_t fw_loglen;

/* The recompiler's code must reach the instruction cache. */
void fw_jit_sync(const uint32_t *start, uint32_t bytes)
{
    DCFlushRange((void *)start, bytes);
    ICInvalidateRange((void *)start, bytes);
}

int fw_jit_selftest(uint32_t seed, uint32_t trials, char *out, size_t out_len);

void plat_log(const char *line)
{
    if (fw_loglen + 1 < sizeof(fw_logbuf)) {
        int n = snprintf(fw_logbuf + fw_loglen, sizeof(fw_logbuf) - fw_loglen, "%s\n", line);
        if (n > 0)
            fw_loglen += (size_t)n;
        if (fw_loglen >= sizeof(fw_logbuf))
            fw_loglen = sizeof(fw_logbuf) - 1;
    }
    SYS_Report("fliwheel: %s\n", line);
}

/* How the app's own screen is drawn: one textured quad over the display.
 * The game's drawing leaves the chip set up its own way. */
static void ui_state(void)
{
    GX_SetViewport(0, 0, mode->fbWidth, mode->efbHeight, 0, 1);
    GX_SetScissor(0, 0, mode->fbWidth, mode->efbHeight);
    GX_SetBlendMode(GX_BM_NONE, GX_BL_ONE, GX_BL_ZERO, GX_LO_CLEAR);
    GX_SetAlphaCompare(GX_ALWAYS, 0, GX_AOP_AND, GX_ALWAYS, 0);
    GX_SetCopyFilter(mode->aa, mode->sample_pattern, GX_TRUE, mode->vfilter);
    GX_ClearVtxDesc();
    GX_SetVtxDesc(GX_VA_POS, GX_DIRECT);
    GX_SetVtxDesc(GX_VA_TEX0, GX_DIRECT);
    GX_SetVtxAttrFmt(GX_VTXFMT0, GX_VA_POS, GX_POS_XY, GX_F32, 0);
    GX_SetVtxAttrFmt(GX_VTXFMT0, GX_VA_TEX0, GX_TEX_ST, GX_F32, 0);
    GX_SetNumChans(0);
    GX_SetNumTexGens(1);
    GX_SetTexCoordGen(GX_TEXCOORD0, GX_TG_MTX2x4, GX_TG_TEX0, GX_IDENTITY);
    GX_SetNumTevStages(1);
    GX_SetTevOrder(GX_TEVSTAGE0, GX_TEXCOORD0, GX_TEXMAP0, GX_COLORNULL);
    GX_SetTevOp(GX_TEVSTAGE0, GX_REPLACE);

    Mtx44 proj;
    guOrtho(proj, 0, 480, 0, 640, 0, 1);
    GX_LoadProjectionMtx(proj, GX_ORTHOGRAPHIC);
    Mtx view;
    guMtxIdentity(view);
    GX_LoadPosMtxImm(view, GX_PNMTX0);

}

static void video_init(void)
{
    VIDEO_Init();
    mode = VIDEO_GetPreferredMode(NULL);
    for (int i = 0; i < 2; i++)
        xfb[i] = MEM_K0_TO_K1(SYS_AllocateFramebuffer(mode));
    VIDEO_Configure(mode);
    VIDEO_SetNextFramebuffer(xfb[0]);
    VIDEO_SetBlack(false);
    VIDEO_Flush();
    VIDEO_WaitVSync();

    GX_Init(fifo, sizeof(fifo));
    GX_SetCopyClear((GXColor){ 0, 0, 0, 255 }, GX_MAX_Z24);
    GX_SetViewport(0, 0, mode->fbWidth, mode->efbHeight, 0, 1);
    float yscale = GX_GetYScaleFactor(mode->efbHeight, mode->xfbHeight);
    u32 lines = GX_SetDispCopyYScale(yscale);
    GX_SetScissor(0, 0, mode->fbWidth, mode->efbHeight);
    GX_SetDispCopySrc(0, 0, mode->fbWidth, mode->efbHeight);
    GX_SetDispCopyDst(mode->fbWidth, lines);
    GX_SetCopyFilter(mode->aa, mode->sample_pattern, GX_TRUE, mode->vfilter);
    GX_SetPixelFmt(GX_PF_RGB8_Z24, GX_ZC_LINEAR);
    GX_SetCullMode(GX_CULL_NONE);

    GX_InitTexObj(&texture, texels, UI_W, UI_H, GX_TF_RGB565, GX_CLAMP, GX_CLAMP, GX_FALSE);
    gpu_init();
}

bool plat_init(int argc, char **argv)
{
    plat_log("start");
    /* Rust panics and allocation failures print to stderr: send it to the log. */
    SYS_STDIO_Report(true);
    video_init();
    plat_log("video up");
    SYS_SetPowerCallback(on_power);
    SYS_SetResetCallback(on_reset);
    if (!fatInitDefault())
        plat_log("no SD card or USB drive");
    plat_log("storage done");
    INPUT_Init();
    plat_log("input up");
    /* games/jittest asks for the recompiler's self test (test harnesses). */
    char test[300];
    snprintf(test, sizeof(test), "%sgames/jittest", base);
    FILE *wanted = fopen(test, "r");
    if (wanted) {
        fclose(wanted);
        static char difference[1024];
        plat_log("jit test running");
        if (fw_jit_selftest(1, 20000, difference, sizeof(difference)))
            plat_log(difference);
        else
            plat_log("jit test passed");
    }
    INPUT_SetScreenSize(640, 480);
    if (argc > 0 && argv[0] && strchr(argv[0], '/')) {
        snprintf(base, sizeof(base), "%s", argv[0]);
        strrchr(base, '/')[1] = 0;
    }
    WIIUPDATE_SetAppPath(argc > 0 ? argv[0] : NULL);
    return true;
}

void plat_exit(void)
{
    AUDIO_StopDMA();
    INPUT_Shutdown();
    VIDEO_SetBlack(true);
    VIDEO_Flush();
    VIDEO_WaitVSync();
}

#ifdef FW_PROFILE
void profile_tick(void);
#endif

bool plat_poll(PlatInput *in)
{
#ifdef FW_PROFILE
    profile_tick();
#endif
    static const struct { u32 wii; uint32_t app; } map[] = {
        { WPAD_BUTTON_UP, PB_UP }, { WPAD_BUTTON_DOWN, PB_DOWN },
        { WPAD_BUTTON_LEFT, PB_LEFT }, { WPAD_BUTTON_RIGHT, PB_RIGHT },
        { WPAD_BUTTON_A, PB_SELECT }, { WPAD_BUTTON_B, PB_MENU },
        { WPAD_BUTTON_MINUS, PB_WHEEL_CCW }, { WPAD_BUTTON_PLUS, PB_WHEEL_CW },
        { WPAD_BUTTON_1, PB_WHEEL_CCW }, { WPAD_BUTTON_2, PB_WHEEL_CW },
        { WPAD_BUTTON_HOME, PB_QUIT },
    };
    INPUT_Update();
    u32 held = INPUT_ButtonsHeld();
    memset(in, 0, sizeof(*in));
    in->touch = -1;
    for (unsigned i = 0; i < sizeof(map) / sizeof(map[0]); i++)
        if (held & map[i].wii)
            in->held |= map[i].app;
    float x = 0, y = 0;
    INPUT_Stick(INPUT_STICK_LEFT, &x, &y, NULL);
    in->stick_x = x;
    in->stick_y = y;
    return !powered_off;
}

void plat_present(const uint32_t *argb)
{
    /* RGB565 in GX's 4x4 tiles. */
    uint16_t *out = texels;
    for (int y = 0; y < UI_H; y += 4)
        for (int x = 0; x < UI_W; x += 4)
            for (int j = 0; j < 4; j++) {
                const uint32_t *p = argb + (y + j) * UI_W + x;
                for (int i = 0; i < 4; i++) {
                    uint32_t c = p[i];
                    *out++ = (uint16_t)((c >> 8 & 0xf800) | (c >> 5 & 0x07e0) | (c >> 3 & 0x001f));
                }
            }
    DCFlushRange(texels, sizeof(texels));
    /* A game drawn by the chip is shown from its own texture. */
    gpu_suspend();
    ui_state();
    GXTexObj *game = gpu_front();
    GX_InvalidateTexAll();
    GX_LoadTexObj(game ? game : &texture, GX_TEXMAP0);
    GX_Begin(GX_QUADS, GX_VTXFMT0, 4);
    GX_Position2f32(0, 0);
    GX_TexCoord2f32(0, 0);
    GX_Position2f32(640, 0);
    GX_TexCoord2f32(1, 0);
    GX_Position2f32(640, 480);
    GX_TexCoord2f32(1, 1);
    GX_Position2f32(0, 480);
    GX_TexCoord2f32(0, 1);
    GX_End();
    back ^= 1;
    GX_DrawDone();
    /* Until a refresh has passed, the TV is still showing this buffer. A game
     * slower than the screen never waits here. */
    static u32 flipped;
    if (VIDEO_GetRetraceCount() == flipped)
        VIDEO_WaitVSync();
    GX_CopyDisp(xfb[back], GX_TRUE);
    GX_Flush();
    VIDEO_SetNextFramebuffer(xfb[back]);
    VIDEO_Flush();
    flipped = VIDEO_GetRetraceCount();
}

const char *plat_base_dir(void) { return base; }

uint64_t plat_millis(void) { return ticks_to_millisecs(gettime()); }

#define BLOCK 1024 /* stereo frames */
static int16_t dma[2][BLOCK * 2] ATTRIBUTE_ALIGN(32);
static int dma_at;

static void on_dma(void)
{
    dma_at ^= 1;
    mixer_fill(dma[dma_at], BLOCK);
    DCFlushRange(dma[dma_at], sizeof(dma[dma_at]));
    AUDIO_InitDMA((u32)dma[dma_at], sizeof(dma[dma_at]));
}

void plat_audio_start(void)
{
    AUDIO_Init(NULL);
    AUDIO_SetDSPSampleRate(AI_SAMPLERATE_48KHZ);
    AUDIO_RegisterDMACallback(on_dma);
    DCFlushRange(dma, sizeof(dma));
    AUDIO_InitDMA((u32)dma[0], sizeof(dma[0]));
    AUDIO_StartDMA();
}

void plat_audio_pump(void) {}

/* The mixer runs in the DMA interrupt, so masking interrupts is the lock. */
static u32 irq_level;
static int irq_depth;
void plat_audio_lock(void)
{
    u32 level = IRQ_Disable();
    if (!irq_depth++)
        irq_level = level;
}

void plat_audio_unlock(void)
{
    if (!--irq_depth)
        IRQ_Restore(irq_level);
}

void plat_update_start(void)
{
    WIIUPDATE_Start("quatric", FW_UPDATE_REPO, FW_VERSION);
}

const char *plat_update_notice(void)
{
    static char line[64];
    if (WIIUPDATE_TakeNotice())
        snprintf(line, sizeof(line), "UPDATE AVAILABLE");
    return line[0] ? line : NULL;
}
