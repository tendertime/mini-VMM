use anyhow::{bail, Context};

use crate::constants::{
    BOOT_PARAMS_ADDRESS, CMDLINE_ADDRESS, KERNEL_64_ENTRY_OFFSET, KERNEL_LOAD_ADDRESS, MEMORY_SIZE,
};
use crate::memory::VmMemory;

const SETUP_SECTS_OFFSET: usize = 0x1f1;
const BOOT_FLAG_OFFSET: usize = 0x1fe;
const HEADER_OFFSET: usize = 0x202;
const VERSION_OFFSET: usize = 0x206;
const TYPE_OF_LOADER_OFFSET: usize = 0x210;
const LOADFLAGS_OFFSET: usize = 0x211;
const HEAP_END_PTR_OFFSET: usize = 0x224;
const CMD_LINE_PTR_OFFSET: usize = 0x228;
const XLOADFLAGS_OFFSET: usize = 0x236;
const CMDLINE_SIZE_OFFSET: usize = 0x238;
const E820_ENTRIES_OFFSET: usize = 0x1e8;
const E820_TABLE_OFFSET: usize = 0x2d0;
const BOOT_PARAMS_SIZE: usize = 4096;
const CAN_USE_HEAP: u8 = 0x80;
const XLF_KERNEL_64: u16 = 1 << 0;
const E820_RAM: u32 = 1;
const E820_RESERVED: u32 = 2;

#[derive(Debug, Clone, Copy)]
pub struct GuestBootInfo {
    pub entry: u64,
    pub boot_params: u64,
}

pub fn load_bzimage(
    memory: &mut VmMemory,
    image: &[u8],
    cmdline: &str,
) -> anyhow::Result<GuestBootInfo> {
    validate_header(image)?;

    let setup_size = setup_size(image);
    if image.len() <= setup_size {
        bail!(
            "bzImage is too small: image_len={}, setup_size={}",
            image.len(),
            setup_size
        );
    }

    let kernel = &image[setup_size..];
    memory
        .write(KERNEL_LOAD_ADDRESS as usize, kernel)
        .context("failed to load protected-mode kernel payload")?;

    let mut boot_params = [0_u8; BOOT_PARAMS_SIZE];
    let setup_copy_len = setup_size.min(BOOT_PARAMS_SIZE);
    boot_params[..setup_copy_len].copy_from_slice(&image[..setup_copy_len]);

    boot_params[TYPE_OF_LOADER_OFFSET] = 0xff;
    boot_params[LOADFLAGS_OFFSET] |= CAN_USE_HEAP;
    write_u16(&mut boot_params, HEAP_END_PTR_OFFSET, 0xe000);
    write_u32(
        &mut boot_params,
        CMD_LINE_PTR_OFFSET,
        CMDLINE_ADDRESS as u32,
    );
    write_u32(
        &mut boot_params,
        CMDLINE_SIZE_OFFSET,
        cmdline.len() as u32 + 1,
    );
    write_e820_table(&mut boot_params);

    // TODO: Support initrd fields, setup_data, relocatable kernels and KASLR control.
    memory
        .write(BOOT_PARAMS_ADDRESS as usize, &boot_params)
        .context("failed to write Linux boot_params")?;

    let mut cmdline_bytes = Vec::with_capacity(cmdline.len() + 1);
    cmdline_bytes.extend_from_slice(cmdline.as_bytes());
    cmdline_bytes.push(0);
    memory
        .write(CMDLINE_ADDRESS as usize, &cmdline_bytes)
        .context("failed to write Linux command line")?;

    Ok(GuestBootInfo {
        // Minimal Linux x86_64 direct boot entry. A fuller loader should honor
        // more setup_header fields instead of relying on this common offset.
        entry: KERNEL_LOAD_ADDRESS + KERNEL_64_ENTRY_OFFSET,
        boot_params: BOOT_PARAMS_ADDRESS,
    })
}

fn validate_header(image: &[u8]) -> anyhow::Result<()> {
    if image.len() < BOOT_PARAMS_SIZE {
        bail!("bzImage is too small to contain a Linux setup header");
    }

    if read_u16(image, BOOT_FLAG_OFFSET) != 0xaa55 {
        bail!("invalid bzImage boot flag");
    }

    if &image[HEADER_OFFSET..HEADER_OFFSET + 4] != b"HdrS" {
        bail!("missing Linux setup header signature");
    }

    let version = read_u16(image, VERSION_OFFSET);
    if version < 0x020c {
        bail!(
            "Linux boot protocol {:#x} is too old; need at least 0x020c",
            version
        );
    }

    let xloadflags = read_u16(image, XLOADFLAGS_OFFSET);
    if xloadflags & XLF_KERNEL_64 == 0 {
        bail!("bzImage does not advertise a 64-bit kernel entry");
    }

    Ok(())
}

fn setup_size(image: &[u8]) -> usize {
    let setup_sects = match image[SETUP_SECTS_OFFSET] {
        0 => 4,
        value => value as usize,
    };
    (setup_sects + 1) * 512
}

fn write_e820_table(boot_params: &mut [u8; BOOT_PARAMS_SIZE]) {
    let entries = [
        (0x0000_0000_u64, 0x0009_fc00_u64, E820_RAM),
        (0x0009_fc00_u64, 0x0006_0400_u64, E820_RESERVED),
        (
            KERNEL_LOAD_ADDRESS,
            MEMORY_SIZE as u64 - KERNEL_LOAD_ADDRESS,
            E820_RAM,
        ),
    ];

    boot_params[E820_ENTRIES_OFFSET] = entries.len() as u8;
    for (index, (addr, size, entry_type)) in entries.into_iter().enumerate() {
        let offset = E820_TABLE_OFFSET + index * 20;
        write_u64(boot_params, offset, addr);
        write_u64(boot_params, offset + 8, size);
        write_u32(boot_params, offset + 16, entry_type);
    }
}

fn read_u16(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn write_u16(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn write_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_u64(data: &mut [u8], offset: usize, value: u64) {
    data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
}
