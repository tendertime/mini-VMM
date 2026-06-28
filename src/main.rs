mod bzimage;
mod constants;
mod cpu;
mod memory;
mod vm;

use anyhow::{bail, Context};
use log::info;
use std::fs;
use vm::Vm;

const DEFAULT_CMDLINE: &str =
    "console=ttyS0 earlyprintk=serial,ttyS0,115200 noapic nolapic acpi=off panic=-1";

fn main() -> anyhow::Result<()> {
    if std::env::var("RUST_LOG").is_err() {
        std::env::set_var("RUST_LOG", "info");
    }
    env_logger::init();

    let mut args = std::env::args().skip(1);
    let Some(kernel_path) = args.next() else {
        bail!("usage: rust-vmm <path-to-bzImage> [kernel-command-line]");
    };
    let cmdline = args.next().unwrap_or_else(|| DEFAULT_CMDLINE.to_string());

    println!("=== Rust-VMM Starting ===");
    info!("Starting Rust-VMM...");

    let mut vm = Vm::new().context("Failed to create VM")?;
    info!("VM created successfully");

    let kernel = fs::read(&kernel_path)
        .with_context(|| format!("Failed to read kernel image {}", kernel_path))?;
    vm.load_bzimage(&kernel, &cmdline)
        .context("Failed to load bzImage")?;
    info!("bzImage loaded");

    info!("Running VM...");
    vm.run().context("Failed to run VM")?;

    info!("VM execution completed");

    Ok(())
}
