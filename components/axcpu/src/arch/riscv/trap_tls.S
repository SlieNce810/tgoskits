.section .text
.balign 256
.global trap_vector_base
trap_vector_base:
    // UnikernelTls keeps the CPU-area prefix in the scratch CSR (sscratch on
    // S-mode, mscratch on M-mode) and task TLS in tp. Preserve interrupted
    // temporaries in the CPU-owned runtime anchor before selecting a stack
    // from the previous privilege field in sstatus.SPP / mstatus.MPP.
    TRAP_CSRRW_SCRATCH t0, t0
    STR_BYTE t1, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {entry_scratch1_offset})
    TRAP_CSRR_SCRATCH t1
    STR_BYTE t1, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {entry_scratch0_offset})
    TRAP_CSRW_SCRATCH t0

    TRAP_CSRR_STATUS t1
    TRAP_BRANCH_IF_NOT_KERNEL t1, t1, .Ltrap_from_user

    addi    sp, sp, -{trapframe_size}
    STR     zero, sp, 0
    PUSH_GENERAL_REGS
    LDR_BYTE t1, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {entry_scratch0_offset})
    STR     t1, sp, 5
    LDR_BYTE t1, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {entry_scratch1_offset})
    STR     t1, sp, 6
    addi    t1, sp, {trapframe_size}
    STR     t1, sp, 2
    j       .Ltrap_saved

.Ltrap_from_user:
    LDR_BYTE t1, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {user_trap_frame_offset})
    STR     sp, t1, 2
    mv      sp, t1
    PUSH_GENERAL_REGS
    LDR_BYTE t1, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {entry_scratch0_offset})
    STR     t1, sp, 5
    LDR_BYTE t1, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {entry_scratch1_offset})
    STR     t1, sp, 6

.Ltrap_saved:
    TRAP_CSRR_EPC t1
    TRAP_CSRR_STATUS t2
    STR     t1, sp, 32
    STR     t2, sp, 33
    TRAP_SAVE_EXTRA_CSRS
    TRAP_CSRW_SCRATCH t0
    .option push
    .option norelax
    lla     gp, __global_pointer$
    .option pop

    TRAP_BRANCH_IF_NOT_KERNEL t2, t2, .Lexit_user
    mv      a0, sp
    la      ra, .Ltrap_return
    j       riscv_trap_handler

.Lexit_user:
    TRAP_CSRR_SCRATCH t0
    LDR_BYTE sp, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {kernel_stack_pointer_offset})
    LDR     s0, sp, 0
    LDR     s1, sp, 1
    LDR     s2, sp, 2
    LDR     s3, sp, 3
    LDR     s4, sp, 4
    LDR     s5, sp, 5
    LDR     s6, sp, 6
    LDR     s7, sp, 7
    LDR     s8, sp, 8
    LDR     s9, sp, 9
    LDR     s10, sp, 10
    LDR     s11, sp, 11
    LDR     ra, sp, 12
    LDR     gp, sp, 13
    LDR     tp, sp, 14
    addi    sp, sp, 16 * XLENB
    ret

.global enter_user
enter_user:
    addi    sp, sp, -16 * XLENB
    STR     s0, sp, 0
    STR     s1, sp, 1
    STR     s2, sp, 2
    STR     s3, sp, 3
    STR     s4, sp, 4
    STR     s5, sp, 5
    STR     s6, sp, 6
    STR     s7, sp, 7
    STR     s8, sp, 8
    STR     s9, sp, 9
    STR     s10, sp, 10
    STR     s11, sp, 11
    STR     ra, sp, 12
    STR     gp, sp, 13
    STR     tp, sp, 14
    TRAP_CSRR_SCRATCH t0
    STR_BYTE sp, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {kernel_stack_pointer_offset})
    STR_BYTE a0, t0, %lo(__AX_CPU_AREA_ARCH_STATE_OFFSET + {user_trap_frame_offset})
    mv      sp, a0

.Ltrap_return:
    TRAP_RESTORE_EXTRA_CSRS
    LDR     t0, sp, 32
    LDR     t1, sp, 33
    TRAP_CSRW_EPC t0
    TRAP_CSRW_STATUS t1
    TRAP_BRANCH_IF_NOT_KERNEL t1, t2, .Lrestore_user_context
    RESTORE_KERNEL_CONTEXT
    j       .Lrestore_context_done
.Lrestore_user_context:
    RESTORE_USER_CONTEXT
.Lrestore_context_done:
    LDR     sp, sp, 2
    TRAP_RETURN
