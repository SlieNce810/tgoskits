use ax_config::{CommonDefaults, CommonPreset, LogLevel, RuntimeOptions, boards};

use super::ArceosPreset;

pub(super) static ESP32P4_DEVKIT: ArceosPreset = ArceosPreset {
    name: "esp32p4-devkit",
    common: CommonPreset::new(
        &boards::ESP32P4_DEVKIT,
        CommonDefaults {
            log: LogLevel::Info,
            max_cpu_num: Some(1),
            runtime: RuntimeOptions {
                task_stack_size: Some(16 * 1024),
                thread_capacity: Some(32),
                kernel_thread_stack_size: Some(16 * 1024),
                ..CommonDefaults::DEFAULT.runtime
            },
        },
    )
    .with_feature_sets(&[&["esp32p4"]])
    .with_env(&[
        ("AX_BOARD", "esp32p4-devkit"),
        ("AX_PLATFORM_CRATE", "axplat_dyn"),
        ("CARGO_PROFILE_RELEASE_OPT_LEVEL", "z"),
    ]),
    package: "rv32-freestanding-smoke",
    to_bin: false,
    freestanding: true,
    app_c: None,
};

pub(super) static ESP32P4_DEVKIT_FPU: ArceosPreset = ArceosPreset {
    name: "esp32p4-devkit-fpu",
    common: CommonPreset::new(
        &boards::ESP32P4_DEVKIT_FPU,
        CommonDefaults {
            log: LogLevel::Info,
            max_cpu_num: Some(2),
            runtime: RuntimeOptions {
                task_stack_size: Some(16 * 1024),
                thread_capacity: Some(32),
                kernel_thread_stack_size: Some(16 * 1024),
                ..CommonDefaults::DEFAULT.runtime
            },
        },
    )
    .with_feature_sets(&[&["esp32p4", "fp-simd"]])
    .with_env(&[
        ("AX_BOARD", "esp32p4-devkit-fpu"),
        ("AX_PLATFORM_CRATE", "axplat_dyn"),
        ("CARGO_PROFILE_RELEASE_OPT_LEVEL", "z"),
    ]),
    package: "rv32-freestanding-smoke",
    to_bin: false,
    freestanding: true,
    app_c: None,
};

pub(super) static ESP32P4_DEVKIT_FULL: ArceosPreset = ArceosPreset {
    name: "esp32p4-devkit-full",
    common: CommonPreset::new(
        &boards::ESP32P4_DEVKIT_FULL,
        CommonDefaults {
            log: LogLevel::Info,
            max_cpu_num: Some(2),
            runtime: RuntimeOptions {
                task_stack_size: Some(32 * 1024),
                thread_capacity: Some(64),
                kernel_thread_stack_size: Some(32 * 1024),
                ..CommonDefaults::DEFAULT.runtime
            },
        },
    )
    .with_feature_sets(&[&["esp32p4", "fp-simd"]])
    .with_env(&[
        ("AX_BOARD", "esp32p4-devkit-full"),
        ("AX_PLATFORM_CRATE", "axplat_dyn"),
        ("CARGO_PROFILE_RELEASE_OPT_LEVEL", "z"),
    ]),
    package: "rv32-freestanding-smoke",
    to_bin: false,
    freestanding: true,
    app_c: None,
};

pub(super) static ESP32P4_DEVKIT_SHELL: ArceosPreset = ArceosPreset {
    name: "esp32p4-devkit-shell",
    common: CommonPreset::new(
        &boards::ESP32P4_DEVKIT_FULL,
        CommonDefaults {
            log: LogLevel::Info,
            max_cpu_num: Some(2),
            runtime: RuntimeOptions {
                task_stack_size: Some(32 * 1024),
                thread_capacity: Some(64),
                kernel_thread_stack_size: Some(32 * 1024),
                ..CommonDefaults::DEFAULT.runtime
            },
        },
    )
    .with_feature_sets(&[&[
        "arceos-nommu",
        "esp-idf",
        "tlsf",
        "fp-simd",
        "esp32p4-dsi",
        "esp32p4-camera",
        "esp32p4-tof",
        "esp32p4-dwc2",
        "esp32p4-sdmmc",
    ]])
    .with_env(&[
        ("AX_BOARD", "esp32p4-devkit-full"),
        ("AX_PLATFORM_CRATE", "axplat_dyn"),
        ("AX_ARCH", "riscv32"),
        ("AX_PLATFORM", "ESP32-P4-DevKit-Full"),
        ("CARGO_PROFILE_RELEASE_OPT_LEVEL", "z"),
    ]),
    package: "arceos-shell",
    to_bin: false,
    freestanding: false,
    app_c: None,
};
