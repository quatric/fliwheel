ENTRY(_start)
SECTIONS {
    . = 0x18000000;
    .text : { *(.header) *(.text*) *(.rodata*) *(.data*) *(.bss*) }
}
