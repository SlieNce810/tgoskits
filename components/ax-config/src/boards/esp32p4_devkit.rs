use super::{Board, StaticBoard, TARGET_RISCV32, TARGET_RISCV32_F};

pub static ESP32P4_DEVKIT: Board = Board {
    id: "esp32p4-devkit",
    target: TARGET_RISCV32,
};

pub static ESP32P4_DEVKIT_FPU: Board = Board {
    id: "esp32p4-devkit-fpu",
    target: TARGET_RISCV32_F,
};

pub static ESP32P4_DEVKIT_FULL: Board = Board {
    id: "esp32p4-devkit-full",
    target: TARGET_RISCV32_F,
};

pub(super) static RESOURCES: StaticBoard = StaticBoard {
    model: "ESP32-P4-DevKit",
    linker_script: include_str!("esp32p4_devkit.ld"),
    enable_psram: false,
};

pub(super) static FULL_RESOURCES: StaticBoard = StaticBoard {
    model: "ESP32-P4-DevKit-Full",
    linker_script: include_str!("esp32p4_devkit.ld"),
    enable_psram: true,
};
