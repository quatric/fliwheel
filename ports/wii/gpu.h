#ifndef FW_WII_GPU_H
#define FW_WII_GPU_H
#include <gccore.h>
#include <stdbool.h>

void gpu_init(void);
/* Before the app draws its own screen: keep the game's picture safe. */
void gpu_suspend(void);
/* The game's last finished frame, or NULL if the chip is not drawing one. */
GXTexObj *gpu_front(void);
void gpu_reset(void);

#endif
