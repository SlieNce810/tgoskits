use super::{Board, StaticBoard, TARGET_RISCV32};

pub static ESP32P4_DEVKIT: Board = Board {
    id: "esp32p4-devkit",
    target: TARGET_RISCV32,
};

pub(super) static RESOURCES: StaticBoard = StaticBoard {
    model: "ESP32-P4-DevKit",
    linker_script: include_str!("esp32p4_devkit.ld"),
};
