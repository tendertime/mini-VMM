mod constants;
mod cpu;
mod memory;
mod vm;

use anyhow::Context;
use log::info;
use vm::Vm;

// 16位实模式代码：输出 "Hi" 然后停机
// 实模式下使用 16 位寄存器
static BOOT_CODE: &[u8] = &[
    // mov ax, 0x4865  ; 'H' 'e'
    0xB8, 0x65, 0x48, // mov dx, 0x3F8    ; debug port
    0xBA, 0xF8, 0x03, // out dx, ax       ; 输出 "He"
    0xEF, // mov ax, 0x6C6C   ; 'l' 'l'
    0xB8, 0x6C, 0x6C, // out dx, ax
    0xEF, // mov ax, 0x216F   ; 'o' '!'
    0xB8, 0x6F, 0x21, // out dx, ax
    0xEF, // hlt
    0xF4,
];

fn main() -> anyhow::Result<()> {
    // 初始化日志，允许 RUST_LOG 环境变量控制日志级别
    // 如果未设置 RUST_LOG，默认使用 Info 级别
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
