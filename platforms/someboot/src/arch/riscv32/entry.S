/* Machine-mode RV32 entry points for primary (hart 0) and secondary (hart 1) cores. */
.section .head.text,"ax"
.global _start
_start:
    csrci mstatus, 8
    csrr t0, mhartid
    bnez t0, _start_secondary
    .option push
    .option norelax
    la sp, __stack_top
    la gp, __global_pointer$
    la t0, __bss_start
    la t1, __bss_end
    .option pop
1:
    bgeu t0, t1, 2f
    sw zero, 0(t0)
    addi t0, t0, 4
    j 1b
2:
    tail __someboot_main

.global _start_secondary
_start_secondary:
    csrci mstatus, 8
    .option push
    .option norelax
    la sp, __stack_cpu1_top
    la gp, __global_pointer$
    .option pop
    tail __someboot_secondary_main
