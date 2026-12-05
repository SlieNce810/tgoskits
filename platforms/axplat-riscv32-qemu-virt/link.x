OUTPUT_ARCH(riscv)
ENTRY(_start)

MEMORY {
  RAM (rwx) : ORIGIN = 0x80000000, LENGTH = 128M
}

SECTIONS {
  . = ORIGIN(RAM);
  _skernel = .;

  .text : ALIGN(4) {
    _stext = .;
    KEEP(*(.text._start))
    *(.text .text.*)
    _etext = .;
  } > RAM
  ASSERT(_start == ORIGIN(RAM), "_start must reside at the base of RAM")

  .rodata : ALIGN(4) {
    _srodata = .;
    *(.rodata .rodata.*)
    *(.srodata .srodata.*)
    _erodata = .;
  } > RAM

  .init_array : ALIGN(4) {
    __init_array_start = .;
    KEEP(*(.init_array .init_array.*))
    __init_array_end = .;
  } > RAM

  .runtime : ALIGN(8) {
    __sdriver_register = .;
    KEEP(*(.driver.register*))
    __edriver_register = .;

    . = ALIGN(8);
    _ex_table_start = .;
    KEEP(*(__ex_table))
    _ex_table_end = .;

    . = ALIGN(8);
    _nofault_ex_table_start = .;
    KEEP(*(__nofault_ex_table))
    _nofault_ex_table_end = .;

    . = ALIGN(8);
    __axtest_array = .;
    KEEP(*(SORT(.axtest_array)))
    __axtest_array_end = .;

    . = ALIGN(8);
    __axtest_mod_hooks_start = .;
    KEEP(*(SORT(.axtest_mod_hooks)))
    __axtest_mod_hooks_end = .;
  } > RAM

  scope_local : ALIGN(4) {
    __start_scope_local = .;
    KEEP(*(scope_local))
    __stop_scope_local = .;
  } > RAM

  .percpu.init : ALIGN(8) {
    __PERCPU_INIT_START = .;
    KEEP(*(.percpu.init))
    __PERCPU_INIT_END = .;
  } > RAM

  .percpu.align : ALIGN(8) {
    __PERCPU_ALIGN_START = .;
    KEEP(*(.percpu.align))
    __PERCPU_ALIGN_END = .;
    __PERCPU_TEMPLATE_ALIGN_START = .;
    __PERCPU_TEMPLATE_ALIGN_END =
        . + MAX(64, ALIGNOF(.percpu.template));
  } > RAM

  .percpu.template : {
    KEEP(*(.percpu.template.header))
    *(SORT_BY_NAME(.percpu.template.storage*))
    KEEP(*(.percpu.template.end))
  } > RAM
  ASSERT(!DEFINED(__CPU_LOCAL_AREA_PREFIX) ||
         __CPU_LOCAL_AREA_PREFIX == ADDR(.percpu.template),
         "CPU area prefix must be at template offset zero")
  ASSERT(!DEFINED(__CPU_LOCAL_TEMPLATE_END) ||
         __CPU_LOCAL_TEMPLATE_END + 1 ==
             ADDR(.percpu.template) + SIZEOF(.percpu.template),
         "CPU area end sentinel must follow every template object")
  ASSERT(SIZEOF(.percpu.template) <= 16384,
         "per-CPU template exceeds static RV32 PERCPU_STORAGE_SIZE")

  .data : ALIGN(8) {
    _sdata = .;
    *(.data .data.*)
    *(.got .got.*)
    *(.got.plt .got.plt.*)
  } > RAM

  .sdata : ALIGN(4) {
    __global_pointer$ = . + 0x800;
    *(.sdata .sdata.* .gnu.linkonce.s.*)
    *(.sdata2 .sdata2.*)
    _edata = .;
  } > RAM

  .forbidden_kernel_tls (NOLOAD) : {
    *(.tdata .tdata.* .gnu.linkonce.td.*)
    *(.tbss .tbss.* .gnu.linkonce.tb.*)
    *(.tcommon)
  } > RAM
  ASSERT(SIZEOF(.forbidden_kernel_tls) == 0,
         "RV32 static platform does not support kernel TLS")

  .sbss (NOLOAD) : ALIGN(4) {
    __bss_start = .;
    *(.dynsbss)
    *(.sbss .sbss.*)
    *(.scommon)
  } > RAM

  .bss (NOLOAD) : ALIGN(8) {
    *(.dynbss)
    *(.bss .bss.*)
    *(COMMON)
  } > RAM

  .percpu.data (NOLOAD) : ALIGN(MAX(64, ALIGNOF(.percpu.template))) {
    KEEP(*(.percpu.data .percpu.data.*))
    . = ALIGN(4);
    __bss_end = .;
  } > RAM
  ASSERT((__bss_end - __bss_start) % 4 == 0,
         "BSS range must remain 4-byte aligned for word-wise zeroing")

  .boot_stack (NOLOAD) : ALIGN(16) {
    __boot_stack_start = .;
    KEEP(*(.boot_stack .boot_stack.*))
    . = ALIGN(16);
    __boot_stack_end = .;
  } > RAM
  ASSERT(__boot_stack_end - __boot_stack_start >= 16384,
         "boot stack must not be garbage-collected or shrunk")

  . = ALIGN(4096);
  _end = .;
  _ekernel = .;

  PROVIDE(_sbss = __bss_start);
  PROVIDE(_ebss = __bss_end);
  PROVIDE(__bss_stop = __bss_end);
  PROVIDE(boot_stack = __boot_stack_start);
  PROVIDE(boot_stack_top = __boot_stack_end);
  PROVIDE(_stdata = _edata);
  PROVIDE(_etdata = _edata);
  PROVIDE(_stbss = _edata);
  PROVIDE(_etbss = _edata);

  /DISCARD/ : {
    *(.eh_frame .eh_frame.*)
    *(.eh_frame_hdr)
    *(.note .note.*)
    *(.comment)
    *(.gnu.attributes)
  }
}
