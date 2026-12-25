/* The iPod runtime's graphics calls on GX (see core's retail_gl/gpu.rs).
 *
 * The game draws into the top left 320x240 of the EFB. The app also draws
 * its own screen there, so the game's picture is copied out before that and
 * drawn back before the game's next draw. */
#include <gccore.h>
#include <malloc.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "gpu.h"

#define W 320
#define H 240
#define COPY_SIZE (W * H * 4)

typedef struct {
    float x, y;
    uint8_t r, g, b, a;
    float u, v;
} Corner;

typedef struct Texture {
    GXTexObj object;
    void *texels;
    struct Texture *next;
} Texture;

/* The frame in progress, kept while the app draws; and the last whole one. */
static uint8_t *saved, *front;
static GXTexObj saved_object, front_object;
/* Freed once the chip has finished with them. */
static Texture *retired;
static bool drawing;    /* the chip is set up for the game, its picture in place */
static bool have_front; /* a game frame has been presented */

static void free_retired(void)
{
    if (!retired)
        return;
    GX_DrawDone();
    while (retired) {
        Texture *t = retired;
        retired = t->next;
        free(t->texels);
        free(t);
    }
}

static void game_state(void)
{
    GX_SetViewport(0, 0, W, H, 0, 1);
    GX_SetScissor(0, 0, W, H);
    Mtx44 proj;
    guOrtho(proj, 0, H, 0, W, 0, 1);
    GX_LoadProjectionMtx(proj, GX_ORTHOGRAPHIC);
    Mtx view;
    guMtxIdentity(view);
    GX_LoadPosMtxImm(view, GX_PNMTX0);

    GX_ClearVtxDesc();
    GX_SetVtxDesc(GX_VA_POS, GX_DIRECT);
    GX_SetVtxDesc(GX_VA_CLR0, GX_DIRECT);
    GX_SetVtxDesc(GX_VA_TEX0, GX_DIRECT);
    GX_SetVtxAttrFmt(GX_VTXFMT1, GX_VA_POS, GX_POS_XY, GX_F32, 0);
    GX_SetVtxAttrFmt(GX_VTXFMT1, GX_VA_CLR0, GX_CLR_RGBA, GX_RGBA8, 0);
    GX_SetVtxAttrFmt(GX_VTXFMT1, GX_VA_TEX0, GX_TEX_ST, GX_F32, 0);
    GX_SetNumChans(1);
    GX_SetChanCtrl(GX_COLOR0A0, GX_DISABLE, GX_SRC_REG, GX_SRC_VTX, 0, GX_DF_NONE, GX_AF_NONE);
    GX_SetNumTexGens(1);
    GX_SetTexCoordGen(GX_TEXCOORD0, GX_TG_MTX2x4, GX_TG_TEX0, GX_IDENTITY);
    GX_SetNumTevStages(1);
    GX_SetZMode(GX_FALSE, GX_ALWAYS, GX_FALSE);
    GX_SetZCompLoc(GX_FALSE);
    GX_SetColorUpdate(GX_TRUE);
}

/* `texture` NULL draws the corner colours alone. */
static void source(const GXTexObj *texture)
{
    if (texture) {
        GX_LoadTexObj((GXTexObj *)texture, GX_TEXMAP0);
        GX_SetTevOrder(GX_TEVSTAGE0, GX_TEXCOORD0, GX_TEXMAP0, GX_COLOR0A0);
        GX_SetTevOp(GX_TEVSTAGE0, GX_MODULATE);
    } else {
        GX_SetTevOrder(GX_TEVSTAGE0, GX_TEXCOORDNULL, GX_TEXMAP_NULL, GX_COLOR0A0);
        GX_SetTevOp(GX_TEVSTAGE0, GX_PASSCLR);
    }
}

static void quad(const GXTexObj *texture, uint8_t r, uint8_t g, uint8_t b)
{
    static const float corner[4][2] = { { 0, 0 }, { 1, 0 }, { 1, 1 }, { 0, 1 } };
    source(texture);
    GX_SetBlendMode(GX_BM_NONE, GX_BL_ONE, GX_BL_ZERO, GX_LO_CLEAR);
    GX_SetAlphaCompare(GX_ALWAYS, 0, GX_AOP_AND, GX_ALWAYS, 0);
    GX_Begin(GX_QUADS, GX_VTXFMT1, 4);
    for (int i = 0; i < 4; i++) {
        GX_Position2f32(corner[i][0] * W, corner[i][1] * H);
        GX_Color4u8(r, g, b, 255);
        GX_TexCoord2f32(corner[i][0], corner[i][1]);
    }
    GX_End();
}

/* Copy the game's corner of the EFB into `to`. */
static void copy_out(uint8_t *to)
{
    /* The deflicker filter is for the screen; this copy must be exact. */
    GX_SetCopyFilter(GX_FALSE, NULL, GX_FALSE, NULL);
    GX_SetTexCopySrc(0, 0, W, H);
    GX_SetTexCopyDst(W, H, GX_TF_RGBA8, GX_FALSE);
    DCInvalidateRange(to, COPY_SIZE);
    GX_CopyTex(to, GX_FALSE);
    GX_PixModeSync();
    GX_InvalidateTexAll();
}

static void begin(void)
{
    if (drawing)
        return;
    game_state();
    quad(&saved_object, 255, 255, 255);
    drawing = true;
}

void gpu_init(void)
{
    saved = memalign(32, COPY_SIZE);
    front = memalign(32, COPY_SIZE);
    GX_InitTexObj(&saved_object, saved, W, H, GX_TF_RGBA8, GX_CLAMP, GX_CLAMP, GX_FALSE);
    GX_InitTexObjFilterMode(&saved_object, GX_NEAR, GX_NEAR);
    GX_InitTexObj(&front_object, front, W, H, GX_TF_RGBA8, GX_CLAMP, GX_CLAMP, GX_FALSE);
    gpu_reset();
}

void gpu_reset(void)
{
    if (!saved)
        return;
    GX_DrawDone();
    free_retired();
    memset(saved, 0, COPY_SIZE);
    memset(front, 0, COPY_SIZE);
    DCFlushRange(saved, COPY_SIZE);
    DCFlushRange(front, COPY_SIZE);
    GX_InvalidateTexAll();
    drawing = have_front = false;
}

void gpu_suspend(void)
{
    if (drawing) {
        copy_out(saved);
        drawing = false;
    }
}

GXTexObj *gpu_front(void)
{
    return have_front ? &front_object : NULL;
}

void fw_gpu_reset(void)
{
    gpu_reset();
}

void fw_gpu_clear(uint8_t r, uint8_t g, uint8_t b)
{
    if (!drawing) {
        game_state();
        drawing = true;
    }
    quad(NULL, r, g, b);
}

void fw_gpu_present(void)
{
    begin();
    copy_out(front);
    have_front = true;
    free_retired();
}

/* Straight-alpha RGBA to premultiplied, in GX's 4x4 tiles (AR, then GB). */
void *fw_gpu_texture(uint32_t w, uint32_t h, const uint8_t *rgba, bool alpha_only)
{
    if (!w || !h || w > 1024 || h > 1024)
        return NULL;
    uint32_t tiles_w = (w + 3) / 4, tiles_h = (h + 3) / 4;
    uint32_t size = tiles_w * tiles_h * 64;
    Texture *t = malloc(sizeof(*t));
    uint8_t *texels = t ? memalign(32, size) : NULL;
    if (!texels) {
        free(t);
        return NULL;
    }
    uint8_t *out = texels;
    for (uint32_t ty = 0; ty < tiles_h; ty++)
        for (uint32_t tx = 0; tx < tiles_w; tx++, out += 64)
            for (int i = 0; i < 16; i++) {
                uint32_t x = tx * 4 + i % 4, y = ty * 4 + i / 4;
                /* Past the edge, repeat it, so filtering never sees junk. */
                const uint8_t *p = rgba + 4 * ((y < h ? y : h - 1) * w + (x < w ? x : w - 1));
                uint32_t a = p[3];
                uint32_t r = alpha_only ? a : (p[0] * a + 127) / 255;
                uint32_t g = alpha_only ? a : (p[1] * a + 127) / 255;
                uint32_t b = alpha_only ? a : (p[2] * a + 127) / 255;
                out[i * 2] = a;
                out[i * 2 + 1] = r;
                out[32 + i * 2] = g;
                out[32 + i * 2 + 1] = b;
            }
    DCFlushRange(texels, size);
    t->texels = texels;
    GX_InitTexObj(&t->object, texels, w, h, GX_TF_RGBA8, GX_CLAMP, GX_CLAMP, GX_FALSE);
    GX_InvalidateTexAll();
    return t;
}

void fw_gpu_texture_free(void *texture)
{
    Texture *t = texture;
    if (t) {
        t->next = retired;
        retired = t;
    }
}

void fw_gpu_draw(const void *texture, bool linear, bool additive, uint8_t alpha_ref,
                 const Corner *corners, uint32_t count)
{
    begin();
    Texture *t = (Texture *)texture;
    if (t) {
        uint8_t filter = linear ? GX_LINEAR : GX_NEAR;
        GX_InitTexObjFilterMode(&t->object, filter, filter);
    }
    source(t ? &t->object : NULL);
    GX_SetBlendMode(GX_BM_BLEND, GX_BL_ONE, additive ? GX_BL_ONE : GX_BL_INVSRCALPHA, GX_LO_CLEAR);
    GX_SetAlphaCompare(GX_GEQUAL, alpha_ref, GX_AOP_AND, GX_ALWAYS, 0);
    GX_Begin(GX_TRIANGLES, GX_VTXFMT1, count);
    for (uint32_t i = 0; i < count; i++) {
        GX_Position2f32(corners[i].x, corners[i].y);
        GX_Color4u8(corners[i].r, corners[i].g, corners[i].b, corners[i].a);
        GX_TexCoord2f32(corners[i].u, corners[i].v);
    }
    GX_End();
}

/* For a game that reads its own frame: RGB, top row first. */
void fw_gpu_read(uint8_t *rgb)
{
    begin();
    copy_out(saved);
    GX_DrawDone();
    DCInvalidateRange(saved, COPY_SIZE);
    for (int y = 0; y < H; y++)
        for (int x = 0; x < W; x++, rgb += 3) {
            const uint8_t *tile = saved + ((y / 4) * (W / 4) + x / 4) * 64;
            int i = (y % 4) * 4 + x % 4;
            rgb[0] = tile[i * 2 + 1];
            rgb[1] = tile[32 + i * 2];
            rgb[2] = tile[32 + i * 2 + 1];
        }
}
