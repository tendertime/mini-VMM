pub const MEMORY_SIZE: usize = 64 * 1024 * 1024;

pub const KVM_DEVICE_PATH: &str = "/dev/kvm";

pub const IO_PORT_DEBUG: u16 = 0x3F8;

pub const BOOT_ADDRESS: u64 = 0x7C00;
pub const STACK_ADDRESS: u64 = 0x8_0000;

pub const BOOT_PARAMS_ADDRESS: u64 = 0x7000;
pub const CMDLINE_ADDRESS: u64 = 0x2_0000;
pub const KERNEL_LOAD_ADDRESS: u64 = 0x10_0000;
pub const KERNEL_64_ENTRY_OFFSET: u64 = 0x200;

pub const PML4_ADDRESS: u64 = 0x1000;
pub const PDPTE_ADDRESS: u64 = 0x2000;
pub const PDE_ADDRESS: u64 = 0x3000;
pub const GDT_ADDRESS: u64 = 0x5000;

pub const CODE_SELECTOR: u16 = 1 << 3;
pub const DATA_SELECTOR: u16 = 2 << 3;
