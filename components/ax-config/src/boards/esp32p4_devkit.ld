OUTPUT_ARCH(riscv)
ENTRY(_start)

/*
 * ESP32-P4 rev3 (hw_ver3) internal HP L2MEM map (768 KiB total: 0x4FF00000..0x4FFC0000):
 * - 0x4FF00000..0x4FF40000 (256 KiB): L2 Cache backing configured by ESP-IDF bootloader.
 * - 0x4FF40000..0x4FFAEFC0 (~444 KiB): Usable HP SRAM for application data/bss/stacks/heap.
 * - 0x4FFAEFC0..0x4FFC0000 (~68 KiB): 2nd-stage bootloader loader segment & ROM workspace.
 */
__hp_sram_start = 0x4ff40000;
__hp_sram_end = 0x4ffc0000;
__rom_workspace = 0x4ffaefc0;
__image_start = __hp_sram_start;

/* Flash virtual addresses are mapped by the ESP-IDF second-stage bootloader (64 KiB MMU pages). */
MEMORY {
    SRAM (rwx) : ORIGIN = __image_start, LENGTH = __rom_workspace - __image_start
    FLASH (rx) : ORIGIN = 0x40000000, LENGTH = 4M
}
ASSERT(__image_start < __rom_workspace && __rom_workspace < __hp_sram_end, "invalid ESP32-P4 HP SRAM layout")

SECTIONS {
    /* Filled from the application's Cargo metadata before esptool elf2image. */
    .app_descriptor 0x40000020 : {
        _srodata = .;
        BYTE(0)
        . += 255;
    } > FLASH

    .flash.rodata : {
        *(.srodata .srodata.* .rodata .rodata.*)
        . = ALIGN(8);
        _ex_table_start = .;
        KEEP(*(__ex_table))
        _ex_table_end = .;
        . = ALIGN(8);
        _nofault_ex_table_start = .;
        KEEP(*(__nofault_ex_table))
        _nofault_ex_table_end = .;
        . = ALIGN(4);
        __start_scope_local = .;
        KEEP(*(scope_local))
        __stop_scope_local = .;
        _erodata = .;
    } > FLASH

    .text 0x40100100 : {
        _stext = .;
        *(.text .text.* .init.text)
        _etext = .;
    } > FLASH

    .entry ORIGIN(SRAM) : {
        _skernel = .;
        KEEP(*(.head.text))
    } > SRAM

    .data : ALIGN(4) {
        _sdata = .;
        PROVIDE(__global_pointer$ = . + 0x800);
        *(.sdata .sdata.* .data .data.* .got .got.*)
        . = ALIGN(4);
        __init_array_start = .;
        KEEP(*(.init_array .init_array.*))
        __init_array_end = .;
        _edata = .;
    } > SRAM

    .tdata : ALIGN(16) {
        _stdata = .;
        *(.tdata .tdata.* .gnu.linkonce.td.*)
        _etdata = .;
    } > SRAM

    .tbss (NOLOAD) : {
        *(.tbss .tbss.* .gnu.linkonce.tb.*)
        _etbss = .;
    } > SRAM
    ASSERT(ALIGNOF(.tdata) <= 16 && ALIGNOF(.tbss) <= 16, "TLS exceeds runtime alignment")

    .bss (NOLOAD) : ALIGN(4) {
        _sbss = .;
        __bss_start = .;
        *(.sbss .sbss.* .bss .bss.* COMMON)
        . = ALIGN(4);
        __bss_end = .;
        _ebss = .;
    } > SRAM

    .percpu.init : ALIGN(8) {
        __PERCPU_INIT_START = .;
        KEEP(*(.percpu.init))
        __PERCPU_INIT_END = .;
    } > SRAM

    .percpu.align : ALIGN(8) {
        __PERCPU_ALIGN_START = .;
        KEEP(*(.percpu.align))
        __PERCPU_ALIGN_END = .;
        __PERCPU_TEMPLATE_ALIGN_START = .;
        __PERCPU_TEMPLATE_ALIGN_END = . + MAX(64, ALIGNOF(.percpu.template));
    } > SRAM

    .percpu.template : ALIGN(64) {
        KEEP(*(.percpu.template.header))
        *(SORT_BY_NAME(.percpu.template.storage*))
        KEEP(*(.percpu.template.end))
    } > SRAM

    .percpu.runtime (NOLOAD) : ALIGN(4096) {
        __percpu_base = .;
        . += SIZEOF(.percpu.template);
        . = ALIGN(4096);
        __percpu_stride_end = .;
        . += (__percpu_stride_end - __percpu_base);
        __percpu_end = .;
    } > SRAM

    .drivers : ALIGN(8) {
        __sdriver_register = .;
        KEEP(*(.driver.register*))
        __edriver_register = .;
    } > SRAM

    .stack (NOLOAD) : ALIGN(16) {
        __stack_bottom = .;
        . += 24576;
        __stack_top = .;
        __stack_cpu1_bottom = .;
        . += 24576;
        __stack_cpu1_top = .;
    } > SRAM

    . = ALIGN(4096);
    _ekernel = .;
    __heap_start = .;

    ASSERT(__heap_start < ORIGIN(SRAM) + LENGTH(SRAM), "kernel leaves no free HP SRAM")
    ASSERT(__CPU_LOCAL_AREA_PREFIX == ADDR(.percpu.template), "per-CPU header must be first")
    ASSERT(__CPU_LOCAL_TEMPLATE_END + 1 == ADDR(.percpu.template) + SIZEOF(.percpu.template), "per-CPU end sentinel must be last")
    ASSERT(SIZEOF(.percpu.template) <= 16384, "per-CPU template exceeds 16 KiB budget")

    /DISCARD/ : { *(.eh_frame*) }
}
