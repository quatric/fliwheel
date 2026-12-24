#ifndef FLIWHEEL_H
#define FLIWHEEL_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct Fw Fw;

enum { FW_UP, FW_DOWN, FW_LEFT, FW_RIGHT, FW_SELECT, FW_MENU };

/* Sound event kinds; any other value is a one-shot effect to play from path. */
#define FW_AUDIO_VOICE      0x56434500u
#define FW_AUDIO_VOICE_STOP 0x56435354u
#define FW_AUDIO_PRELOAD    0x5052454cu
#define FW_AUDIO_MUSIC      0x5354524du
#define FW_AUDIO_MUSIC_STOP 0x53544f50u
#define FW_AUDIO_MUSIC_PAUSE 0x50415553u

typedef struct {
    uint32_t kind;
    uint32_t index;
    float rate;
    float volume;
    char path[512];
} FwAudio;

Fw *fw_open(const char *bundle_dir, char *err, size_t err_len);
void fw_close(Fw *fw);
const char *fw_title(const Fw *fw);
/* 0 running, 1 the game quit, -1 stopped (fw_error). */
int fw_run(Fw *fw, uint32_t cycles);
const char *fw_error(const Fw *fw);
uint32_t fw_frame_count(const Fw *fw);
/* 0xAARRGGBB, valid until the next call. */
const uint32_t *fw_frame(Fw *fw, uint32_t *width, uint32_t *height);
void fw_button(Fw *fw, int button, int down);
void fw_wheel(Fw *fw, float delta);
void fw_touch(Fw *fw, int position);
int fw_next_audio(Fw *fw, FwAudio *out);

#ifdef __cplusplus
}
#endif
#endif
