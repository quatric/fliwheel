/* Sampling profiler, built with `make PROFILE=1`: once a millisecond of
 * emulated or real time, note where the CPU was; after 20 seconds of running
 * a game, log the busiest addresses for profile.py. */
#include <gccore.h>
#include <ogc/lwp_watchdog.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include "plat.h"

#define SLOTS 16384

static struct { uint32_t pc, n; } table[SLOTS];
static uint32_t total;
static syswd_t alarm_id;
static uint64_t first;

static volatile uint32_t interrupted;

/* libogc2's decrementer exception hands its handler the saved registers;
 * the second word is where the CPU was. */
void __real_c_decrementer_handler(const uint32_t *frame);
void __wrap_c_decrementer_handler(const uint32_t *frame)
{
    interrupted = frame[1];
    __real_c_decrementer_handler(frame);
}

static void sample(syswd_t alarm, void *arg)
{
    uint32_t pc = interrupted;
    total++;
    for (uint32_t i = (pc >> 2) % SLOTS, tries = 0; tries < 32; tries++, i = (i + 1) % SLOTS) {
        if (table[i].pc == pc || !table[i].pc) {
            table[i].pc = pc;
            table[i].n++;
            return;
        }
    }
}

static int busier(const void *a, const void *b)
{
    return (int)((const uint32_t *)b)[1] - (int)((const uint32_t *)a)[1];
}

void profile_tick(void)
{
    if (!first) {
        first = gettime();
        struct timespec period = { 0, 997000 };
        SYS_CreateAlarm(&alarm_id);
        SYS_SetPeriodicAlarm(alarm_id, &period, &period, sample, NULL);
    } else if (total && ticks_to_millisecs(gettime() - first) > 20000) {
        SYS_CancelAlarm(alarm_id);
        qsort(table, SLOTS, sizeof table[0], busier);
        char line[64];
        snprintf(line, sizeof line, "samples %u", (unsigned)total);
        plat_log(line);
        for (int i = 0; i < 1500 && table[i].n; i++) {
            snprintf(line, sizeof line, "sample %08x %u", (unsigned)table[i].pc, (unsigned)table[i].n);
            plat_log(line);
        }
        total = 0;
    }
}
