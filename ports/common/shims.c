/* getrandom, which Rust's std calls and the PowerPC and 3DS libc lack. */
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>
#include <time.h>

/* Only used to seed HashMap: no secrets depend on it. */
ssize_t getrandom(void *buf, size_t len, unsigned flags)
{
    static uint64_t state;
    (void)flags;
    if (!state)
        state = (uint64_t)time(NULL) * 0x9e3779b97f4a7c15ull ^ (uintptr_t)buf ^ (uint64_t)clock();
    uint8_t *out = buf;
    for (size_t i = 0; i < len; i++) {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out[i] = (uint8_t)(state >> 24);
    }
    return (ssize_t)len;
}
