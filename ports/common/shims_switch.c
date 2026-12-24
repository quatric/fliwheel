/* Calls Rust's std makes that libnx does not provide. */
#include <sys/types.h>
#include <switch.h>

ssize_t getrandom(void *buf, size_t len, unsigned flags)
{
    (void)flags;
    randomGet(buf, len);
    return (ssize_t)len;
}
