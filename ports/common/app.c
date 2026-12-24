/* The app every console shares: a library of game bundles and the player. */
#include <ctype.h>
#include <dirent.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

#include "fliwheel.h"
#include "font.h"
#include "mixer.h"
#include "plat.h"

#define MAX_GAMES 128
#define ROWS 18
#define PI 3.14159265f

static uint32_t screen[UI_W * UI_H];
static char games[MAX_GAMES][128];
static int game_count;

static void fill(int x, int y, int w, int h, uint32_t c)
{
    for (int j = y; j < y + h; j++)
        for (int i = x; i < x + w; i++)
            if (i >= 0 && i < UI_W && j >= 0 && j < UI_H)
                screen[j * UI_W + i] = c;
}

static void text(int x, int y, const char *s, uint32_t c)
{
    for (; *s && x < UI_W - 5; s++, x += 6) {
        int ch = toupper((unsigned char)*s) - 32;
        if (ch < 0 || ch >= 64)
            ch = '?' - 32;
        for (int col = 0; col < 5; col++)
            for (int row = 0; row < 7; row++)
                if (font5x7[ch][col] >> row & 1)
                    fill(x + col, y + row, 1, 1, c);
    }
}

static int by_name(const void *a, const void *b) { return strcmp(a, b); }

static void scan(void)
{
    char dir[600], path[900];
    snprintf(dir, sizeof(dir), "%sgames", plat_base_dir());
    game_count = 0;
    DIR *d = opendir(dir);
    if (!d)
        return;
    struct dirent *e;
    while (game_count < MAX_GAMES && (e = readdir(d))) {
        struct stat st;
        if (e->d_name[0] == '.' || strlen(e->d_name) >= sizeof(games[0]))
            continue;
        snprintf(path, sizeof(path), "%s/%s", dir, e->d_name);
        if (!stat(path, &st) && S_ISDIR(st.st_mode))
            strcpy(games[game_count++], e->d_name);
    }
    closedir(d);
    qsort(games, game_count, sizeof(games[0]), by_name);
}

/* Stick angle as a click wheel position: 0 at the top, clockwise. */
static int wheel_position(float x, float y)
{
    float a = atan2f(x, y);
    if (a < 0)
        a += 2 * PI;
    return (int)(a * 256 / (2 * PI)) & 255;
}

static void play(const char *name)
{
    char path[900], err[256] = "";
    snprintf(path, sizeof(path), "%sgames/%s", plat_base_dir(), name);
    fill(0, 0, UI_W, UI_H, 0xff000000);
    text(8, 8, "LOADING", 0xffffffff);
    plat_present(screen);

    char opening[960];
    snprintf(opening, sizeof(opening), "opening %s", path);
    plat_log(opening);
    Fw *fw = fw_open(path, err, sizeof(err));
    PlatInput in;
    if (!fw) {
        char line[320];
        snprintf(line, sizeof(line), "open failed: %s", err);
        plat_log(line);
        uint32_t before = ~0u;
        while (plat_poll(&in) && !(in.held & ~before & (PB_SELECT | PB_MENU))) {
            before = in.held;
            fill(0, 0, UI_W, UI_H, 0xff200000);
            text(8, 8, "COULD NOT OPEN THE GAME", 0xffffffff);
            for (size_t i = 0; i * 50 < strlen(err); i++) {
                char part[51];
                snprintf(part, sizeof(part), "%s", err + i * 50);
                text(8, 28 + (int)i * 10, part, 0xffc0c0c0);
            }
            plat_present(screen);
        }
        return;
    }
    plat_log("game opened");

    static const uint32_t button_bits[] = { PB_UP, PB_DOWN, PB_LEFT, PB_RIGHT, PB_SELECT, PB_MENU };
    uint32_t before = ~0u;
    int last_position = -1;
    uint32_t reported = 0;
    uint64_t started = plat_millis(), shown = 0;
    uint64_t measured = started, slices = 0, spent = 0;
    int state = 0;
    while (plat_poll(&in) && !(in.held & PB_QUIT) && state == 0) {
        for (int b = 0; b < 6; b++)
            if ((in.held ^ before) & button_bits[b])
                fw_button(fw, b, (in.held & button_bits[b]) != 0);
        if (in.held & ~before & PB_WHEEL_CCW)
            fw_wheel(fw, -1);
        if (in.held & ~before & PB_WHEEL_CW)
            fw_wheel(fw, 1);
        before = in.held;

        /* A finger on the wheel: the touch screen, else a pushed stick. */
        int position = in.touch;
        if (position < 0 && in.stick_x * in.stick_x + in.stick_y * in.stick_y > 0.4f)
            position = wheel_position(in.stick_x, in.stick_y);
        fw_touch(fw, position);
        if (position >= 0 && last_position >= 0) {
            int turn = ((position - last_position + 384) & 255) - 128;
            /* 24 clicks a revolution. */
            int clicks = turn * 24 / 256;
            if (clicks) {
                fw_wheel(fw, (float)clicks);
                last_position = position;
            }
        } else {
            last_position = position;
        }

        /* Run until the next guest frame, or for a 30th of a second. */
        uint32_t frame = fw_frame_count(fw);
        uint64_t until = plat_millis() + 33;
        uint64_t ran = plat_millis();
        do {
            state = fw_run(fw, 20000);
            slices++;
        } while (state == 0 && fw_frame_count(fw) == frame && plat_millis() < until);
        spent += plat_millis() - ran;
        if (plat_millis() - measured >= 5000 && spent) {
            char line[160];
            snprintf(line, sizeof(line), "speed: %llu thousand guest instructions per second, %llu screens in %llu ms",
                     (unsigned long long)(slices * 20000 / spent), (unsigned long long)shown,
                     (unsigned long long)(plat_millis() - started));
            plat_log(line);
            measured = plat_millis();
            slices = spent = 0;
        }

        FwAudio sound;
        while (fw_next_audio(fw, &sound))
            mixer_event(&sound);
        plat_audio_pump();

        uint32_t w, h;
        const uint32_t *pixels = fw_frame(fw, &w, &h);
        for (uint32_t y = 0; y < h && y < UI_H; y++)
            memcpy(screen + y * UI_W, pixels + y * w, (w < UI_W ? w : UI_W) * 4);
        plat_present(screen);
        shown++;

        if (fw_frame_count(fw) / 30 != reported) {
            reported = fw_frame_count(fw) / 30;
            char line[128];
            snprintf(line, sizeof(line), "guest frames %u, host frames %llu, %llu ms",
                     (unsigned)fw_frame_count(fw), (unsigned long long)shown,
                     (unsigned long long)(plat_millis() - started));
            plat_log(line);
        }
    }
    if (state < 0) {
        plat_log(fw_error(fw));
        before = ~0u;
        while (plat_poll(&in) && !(in.held & ~before & (PB_SELECT | PB_MENU))) {
            before = in.held;
            fill(0, 0, UI_W, 40, 0xff200000);
            text(8, 8, "THE GAME STOPPED", 0xffffffff);
            text(8, 22, fw_error(fw), 0xffc0c0c0);
            plat_present(screen);
        }
    }
    fw_close(fw);
    mixer_stop_all();
}

int main(int argc, char **argv)
{
    if (!plat_init(argc, argv))
        return 1;
    plat_audio_start();
    plat_update_start();
    scan();
    plat_log("library ready");

    /* games/autorun.txt names a bundle to start at once (used by test harnesses). */
    char path[600], name[128] = "";
    snprintf(path, sizeof(path), "%sgames/autorun.txt", plat_base_dir());
    FILE *f = fopen(path, "r");
    plat_log(f ? "autorun file found" : path);
    if (f) {
        if (fgets(name, sizeof(name), f))
            name[strcspn(name, "\r\n")] = 0;
        fclose(f);
        if (name[0])
            play(name);
    }

    PlatInput in;
    uint32_t before = ~0u;
    int at = 0;
    while (plat_poll(&in)) {
        uint32_t down = in.held & ~before;
        before = in.held;
        if (down & PB_QUIT)
            break;
        if (game_count) {
            if (down & (PB_UP | PB_WHEEL_CCW))
                at = (at + game_count - 1) % game_count;
            if (down & (PB_DOWN | PB_WHEEL_CW))
                at = (at + 1) % game_count;
            if (down & PB_SELECT) {
                play(games[at]);
                before = ~0u;
                continue;
            }
        }
        fill(0, 0, UI_W, UI_H, 0xff101018);
        text(8, 8, "FLIWHEEL", 0xffffffff);
        const char *notice = plat_update_notice();
        if (notice)
            text(70, 8, notice, 0xffffd060);
        if (!game_count) {
            text(8, 40, "NO GAMES FOUND", 0xffc0c0c0);
            text(8, 54, "COPY GAME BUNDLE FOLDERS TO", 0xffc0c0c0);
            snprintf(path, sizeof(path), "%sgames", plat_base_dir());
            text(8, 68, path, 0xffffffff);
        }
        for (int i = 0, first = at / ROWS * ROWS; i < ROWS && first + i < game_count; i++) {
            if (first + i == at)
                fill(4, 24 + i * 11, UI_W - 8, 11, 0xff3060c0);
            text(8, 26 + i * 11, games[first + i], 0xffffffff);
        }
        text(8, UI_H - 12, "A PLAY   B MENU   HOME/START+SELECT QUIT", 0xff808090);
        plat_present(screen);
    }
    plat_exit();
    return 0;
}
