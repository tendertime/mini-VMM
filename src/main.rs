mod constants;
mod cpu;
mod memory;
mod vm;

use anyhow::Context;
use log::info;
use vm::Vm;

// 64 位长模式代码：向 COM1 输出 "Hello!"，然后停机。
static BOOT_CODE: &[u8] = &[
    0xBA, 0xF8, 0x03, 0x00, 0x00, // mov edx, 0x3f8
    0xB0, b'H', 0xEE, // mov al, 'H'; out dx, al
    0xB0, b'e', 0xEE, // mov al, 'e'; out dx, al
    0xB0, b'l', 0xEE, // mov al, 'l'; out dx, al
    0xB0, b'l', 0xEE, // mov al, 'l'; out dx, al
    0xB0, b'o', 0xEE, // mov al, 'o'; out dx, al
    0xB0, b'!', 0xEE, // mov al, '!'; out dx, al
    0xF4, // hlt
];

fn main() -> anyhow::Result<()> {
    // 允许通过 RUST_LOG 控制日志级别，默认使用 info。
    if std::env::var("RUST_LOG").is_err() {
        std::env::set_var("RUST_LOG", "info");
    }
    env_logger::init();

    println!("=== Rust-VMM Starting ===");
    info!("Starting Rust-VMM...");

    let mut vm = Vm::new().context("Failed to create VM")?;
    info!("VM created successfully");

    vm.load_code(BOOT_CODE)
        .context("Failed to load boot code")?;
    info!("Boot code loaded");

    info!("Running VM...");
    vm.run().context("Failed to run VM")?;

    info!("VM execution completed");

    Ok(())
}
