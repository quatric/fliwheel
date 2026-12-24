/* A small software mixer for the games' WAV effects and music. Compressed
 * formats (.m4a, .mp3) are not decoded and stay silent. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "mixer.h"
#include "plat.h"

#define SAMPLES 64
#define VOICES 12
#define MAX_BYTES (4u << 20)

typedef struct {
    char path[512];
    int16_t *data; /* mono or interleaved stereo */
    uint32_t frames, rate;
    int channels;
    uint32_t used;
} Sample;

typedef struct {
    Sample *s;
    uint32_t pos, step; /* 16.16 */
    int volume;         /* 0..256 */
    bool loop, music, paused;
    uint32_t key;
} Voice;

static Sample samples[SAMPLES];
static Voice voices[VOICES];
static uint32_t tick;

static uint32_t le32(const uint8_t *p) { return p[0] | p[1] << 8 | p[2] << 16 | (uint32_t)p[3] << 24; }
static uint16_t le16(const uint8_t *p) { return (uint16_t)(p[0] | p[1] << 8); }

static bool load_wav(Sample *s, const char *path)
{
    FILE *f = fopen(path, "rb");
    if (!f)
        return false;
    uint8_t head[12], chunk[8], fmt[16];
    bool have_fmt = false, ok = false;
    if (fread(head, 1, 12, f) != 12 || memcmp(head, "RIFF", 4) || memcmp(head + 8, "WAVE", 4))
        goto done;
    while (fread(chunk, 1, 8, f) == 8) {
        uint32_t size = le32(chunk + 4);
        if (!memcmp(chunk, "fmt ", 4) && size >= 16) {
            if (fread(fmt, 1, 16, f) != 16)
                break;
            have_fmt = true;
            fseek(f, (long)(size - 16 + (size & 1)), SEEK_CUR);
        } else if (!memcmp(chunk, "data", 4) && have_fmt) {
            int bits = le16(fmt + 14), ch = le16(fmt + 2);
            if (le16(fmt) != 1 || (bits != 8 && bits != 16) || (ch != 1 && ch != 2))
                break;
            if (size > MAX_BYTES)
                size = MAX_BYTES;
            uint8_t *raw = malloc(size ? size : 1);
            if (!raw)
                break;
            size = (uint32_t)fread(raw, 1, size, f);
            uint32_t n = size / (bits / 8);
            s->data = malloc(n * sizeof(int16_t) + 1);
            if (s->data) {
                for (uint32_t i = 0; i < n; i++)
                    s->data[i] = bits == 16 ? (int16_t)le16(raw + i * 2) : (int16_t)((raw[i] - 128) << 8);
                s->channels = ch;
                s->frames = n / ch;
                s->rate = le32(fmt + 4);
                ok = s->frames > 0;
            }
            free(raw);
            break;
        } else if (fseek(f, (long)(size + (size & 1)), SEEK_CUR)) {
            break;
        }
    }
done:
    fclose(f);
    return ok;
}

static Sample *sample_for(const char *path)
{
    Sample *oldest = &samples[0];
    for (int i = 0; i < SAMPLES; i++) {
        if (samples[i].path[0] && !strcmp(samples[i].path, path)) {
            samples[i].used = ++tick;
            return samples[i].data ? &samples[i] : NULL;
        }
        if (samples[i].used < oldest->used)
            oldest = &samples[i];
    }
    plat_audio_lock();
    for (int v = 0; v < VOICES; v++)
        if (voices[v].s == oldest)
            voices[v].s = NULL;
    plat_audio_unlock();
    free(oldest->data);
    memset(oldest, 0, sizeof(*oldest));
    snprintf(oldest->path, sizeof(oldest->path), "%s", path);
    oldest->used = ++tick;
    if (!load_wav(oldest, path)) {
        free(oldest->data);
        oldest->data = NULL;
        return NULL;
    }
    return oldest;
}

static void play(Sample *s, const FwAudio *e, uint32_t key, bool music)
{
    float rate = e->rate > 0.01f ? e->rate : 1.0f;
    float vol = e->volume < 0 ? 0 : e->volume > 1 ? 1 : e->volume;
    plat_audio_lock();
    Voice *slot = NULL;
    for (int i = 0; i < VOICES; i++) {
        if (voices[i].s && voices[i].key == key && voices[i].music == music && (music || key)) {
            slot = &voices[i];
            break;
        }
        if (!voices[i].s && !slot)
            slot = &voices[i];
    }
    if (!slot)
        slot = &voices[0];
    slot->s = s;
    slot->pos = 0;
    slot->step = (uint32_t)(rate * s->rate * 65536.0f / AUDIO_RATE);
    slot->volume = (int)(vol * 256);
    slot->loop = music && e->index != 0;
    slot->music = music;
    slot->paused = false;
    slot->key = key;
    plat_audio_unlock();
}

static void stop(uint32_t key, bool music)
{
    plat_audio_lock();
    for (int i = 0; i < VOICES; i++)
        if (voices[i].music == music && (music || voices[i].key == key))
            voices[i].s = NULL;
    plat_audio_unlock();
}

void mixer_event(const FwAudio *e)
{
    Sample *s;
    switch (e->kind) {
    case FW_AUDIO_VOICE_STOP:
        stop(e->index, false);
        return;
    case FW_AUDIO_MUSIC_STOP:
        stop(0, true);
        return;
    case FW_AUDIO_MUSIC_PAUSE:
        plat_audio_lock();
        for (int i = 0; i < VOICES; i++)
            if (voices[i].music)
                voices[i].paused = e->index != 0;
        plat_audio_unlock();
        return;
    }
    if (!e->path[0] || !(s = sample_for(e->path)) || e->kind == FW_AUDIO_PRELOAD)
        return;
    play(s, e, e->kind == FW_AUDIO_VOICE ? e->index : 0, e->kind == FW_AUDIO_MUSIC);
}

void mixer_stop_all(void)
{
    plat_audio_lock();
    memset(voices, 0, sizeof(voices));
    plat_audio_unlock();
    for (int i = 0; i < SAMPLES; i++)
        free(samples[i].data);
    memset(samples, 0, sizeof(samples));
}

void mixer_fill(int16_t *out, int frames)
{
    plat_audio_lock();
    for (int n = 0; n < frames; n++) {
        int l = 0, r = 0;
        for (int i = 0; i < VOICES; i++) {
            Voice *v = &voices[i];
            if (!v->s || v->paused)
                continue;
            uint32_t at = v->pos >> 16;
            if (at >= v->s->frames) {
                if (!v->loop) {
                    v->s = NULL;
                    continue;
                }
                v->pos = 0;
                at = 0;
            }
            const int16_t *p = v->s->data + at * v->s->channels;
            l += p[0] * v->volume >> 8;
            r += p[v->s->channels - 1] * v->volume >> 8;
            v->pos += v->step;
        }
        out[n * 2] = (int16_t)(l > 32767 ? 32767 : l < -32768 ? -32768 : l);
        out[n * 2 + 1] = (int16_t)(r > 32767 ? 32767 : r < -32768 ? -32768 : r);
    }
    plat_audio_unlock();
}
