#ifndef FW_MIXER_H
#define FW_MIXER_H

#include <stdint.h>
#include "fliwheel.h"

void mixer_event(const FwAudio *event);
void mixer_stop_all(void);
/* Fill interleaved stereo frames; safe to call from the audio thread. */
void mixer_fill(int16_t *out, int frames);

#endif
