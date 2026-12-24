/* An eapp header in front of a freestanding program. No imports. */
    .section .header, "ax"
    .arm
    .ascii "eapp"
    .word 0x18000000      /* load address */
    .word 1               /* format version */
    .word 0x28            /* header size */
    .word 0               /* imports: none */
    .word _start          /* entry */
    .word 0               /* init */
    .word 0, 0
    .word 0               /* aux */
    .global _start
_start:
    ldr sp, =0x10400000
    bl main
1:  b 1b
