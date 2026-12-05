use ax_config::{CommonDefaults, CommonPreset, LogLevel, boards};

use super::ArceosPreset;

pub(super) static QEMU_RISCV32: ArceosPreset = ArceosPreset {
    name: "qemu-riscv32",
    common: CommonPreset::new(
        &boards::QEMU_RISCV32,
        CommonDefaults {
            log: LogLevel::Warn,
            max_cpu_num: Some(1),
            ..CommonDefaults::DEFAULT
        },
    )
    .with_env(&[("AX_PLATFORM_CRATE", "axplat_riscv32_qemu_virt")]),
    package: "rv32-freestanding-smoke",
    to_bin: true,
    freestanding: true,
    app_c: None,
};
