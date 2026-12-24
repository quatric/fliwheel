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

/* Thread-specific data. Rust's std keeps its thread locals behind pthread
 * keys, but libogc2, wut and libctru ship pthread_key_create without the hook
 * behind it, so it fails and std cannot start. Only the main thread runs Rust
 * here (the audio and updater threads are C), so one table of values is
 * enough. Linked in with -Wl,--wrap. Destructors are never needed: the values
 * live as long as the program. */
#define KEYS 128

static const void *values[KEYS];
static unsigned char used[KEYS];

int __wrap_pthread_key_create(unsigned *key, void (*destructor)(void *))
{
    (void)destructor;
    for (unsigned i = 0; i < KEYS; i++)
        if (!used[i]) {
            used[i] = 1;
            values[i] = NULL;
            *key = i;
            return 0;
        }
    return 11; /* EAGAIN */
}

int __wrap_pthread_key_delete(unsigned key)
{
    if (key < KEYS)
        used[key] = 0;
    return 0;
}

int __wrap_pthread_setspecific(unsigned key, const void *value)
{
    if (key >= KEYS)
        return 22; /* EINVAL */
    values[key] = value;
    return 0;
}

void *__wrap_pthread_getspecific(unsigned key)
{
    return key < KEYS ? (void *)values[key] : NULL;
}
