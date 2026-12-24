/* What each console provides to the shared app (app.c). */
#ifndef FW_PLAT_H
#define FW_PLAT_H

#include <stdbool.h>
#include <stdint.h>

#define UI_W 320
#define UI_H 240

enum {
    PB_UP = 1 << 0, PB_DOWN = 1 << 1, PB_LEFT = 1 << 2, PB_RIGHT = 1 << 3,
    PB_SELECT = 1 << 4, PB_MENU = 1 << 5,
    PB_WHEEL_CCW = 1 << 6, PB_WHEEL_CW = 1 << 7,
    PB_QUIT = 1 << 8, /* leave the game for the library */
};

typedef struct {
    uint32_t held;
    float stick_x, stick_y; /* -1..1, +y up; drives the click wheel */
    int touch;              /* wheel position 0..255 from a touch screen, or -1 */
} PlatInput;

#define AUDIO_RATE 48000

/* argv[0] lets the self updater find the running copy. */
bool plat_init(int argc, char **argv);
void plat_exit(void);
/* False when the system asks the app to close. */
bool plat_poll(PlatInput *in);
/* Show a UI_W x UI_H frame of 0xAARRGGBB and wait for the display. */
void plat_present(const uint32_t *argb);
/* Directory holding games/, with a trailing slash. */
const char *plat_base_dir(void);
uint64_t plat_millis(void);
/* Stereo 16-bit at AUDIO_RATE, pulled from mixer_fill(). */
void plat_audio_start(void);
void plat_audio_pump(void);
void plat_audio_lock(void);
void plat_audio_unlock(void);
/* Start a background check for a newer release; poll returns a notice or NULL. */
void plat_update_start(void);
const char *plat_update_notice(void);
void plat_log(const char *line);

#endif
