use anyhow::{bail, Context};
use kvm_ioctls::{Kvm, VmFd};
use log::debug;

use crate::bzimage::{load_bzimage, GuestBootInfo};
use crate::constants::{GDT_ADDRESS, MEMORY_SIZE, PDE_ADDRESS, PDPTE_ADDRESS, PML4_ADDRESS};
use crate::cpu::Vcpu;
use crate::memory::VmMemory;

pub struct Vm {
    kvm: Kvm,
    vm_fd: VmFd,
    memory: VmMemory,
    vcpu: Vcpu,
    boot_info: Option<GuestBootInfo>,
}

impl Vm {
    pub fn new() -> anyhow::Result<Self> {
        let kvm = match Kvm::new() {
            Ok(k) => k,
            Err(e) => {
                bail!("Kvm::new() error: {:?}", e);
            }
        };

        let vm_fd = match kvm.create_vm() {
            Ok(fd) => fd,
            Err(e) => {
                bail!("create_vm error: {:?}", e);
            }
        };

        let memory = VmMemory::new().context("Failed to allocate VM memory")?;
        let mem_region = kvm_bindings::kvm_userspace_memory_region {
            slot: 0,
            guest_phys_addr: 0,
            memory_size: MEMORY_SIZE as u64,
            userspace_addr: memory.ptr as u64,
            flags: 0,
        };
        debug!("set_user_memory_region params: slot={}, guest_phys_addr={:#x}, memory_size={}, userspace_addr={:#x}, flags={}",
            mem_region.slot, mem_region.guest_phys_addr, mem_region.memory_size, mem_region.userspace_addr, mem_region.flags);
        unsafe {
            if let Err(e) = vm_fd.set_user_memory_region(mem_region) {
                bail!("set_user_memory_region failed: {}", e);
            }
        }

        let vcpu_fd = vm_fd.create_vcpu(0).context("Failed to create vCPU")?;
        let vcpu = Vcpu::new(vcpu_fd);

        Ok(Self {
            kvm,
            vm_fd,
            memory,
            vcpu,
            boot_info: None,
        })
    }

    pub fn load_bzimage(&mut self, image: &[u8], cmdline: &str) -> anyhow::Result<()> {
        let boot_info = load_bzimage(&mut self.memory, image, cmdline)
            .context("Failed to load Linux bzImage")?;
        debug!(
            "Loaded bzImage: entry={:#x}, boot_params={:#x}",
            boot_info.entry, boot_info.boot_params
        );
        self.boot_info = Some(boot_info);
        Ok(())
    }

    fn setup_long_mode_memory(&mut self) -> anyhow::Result<()> {
        const PAGE_PRESENT: u64 = 1 << 0;
        const PAGE_WRITABLE: u64 = 1 << 1;
        const PAGE_HUGE: u64 = 1 << 7;

        // PML4[0] -> PDPTE[0] -> 512 2 MiB huge pages, identity-mapping the first 1 GiB.
        self.memory.write_u64(
            PML4_ADDRESS as usize,
            PDPTE_ADDRESS | PAGE_PRESENT | PAGE_WRITABLE,
        )?;
        self.memory.write_u64(
            PDPTE_ADDRESS as usize,
            PDE_ADDRESS | PAGE_PRESENT | PAGE_WRITABLE,
        )?;
        for index in 0..512 {
            let physical_address = index as u64 * 2 * 1024 * 1024;
            self.memory.write_u64(
                PDE_ADDRESS as usize + index * 8,
                physical_address | PAGE_PRESENT | PAGE_WRITABLE | PAGE_HUGE,
            )?;
        }

        // 64-bit code and data descriptors. KVM gets segment caches from sregs,
        // and the in-memory GDT is kept consistent for guest-visible state.
        let gdt = [0_u64, 0x00af_9b00_0000_ffff_u64, 0x00cf_9300_0000_ffff_u64];
        for (index, descriptor) in gdt.into_iter().enumerate() {
            self.memory
                .write_u64(GDT_ADDRESS as usize + index * 8, descriptor)?;
        }

        Ok(())
    }

    pub fn run(&mut self) -> anyhow::Result<()> {
        self.setup_long_mode_memory()
            .context("Failed to prepare long mode memory")?;
        let boot_info = self
            .boot_info
            .context("No guest kernel was loaded before VM run")?;
        if let Err(e) = self.vcpu.setup_registers(boot_info) {
            bail!("setup_registers error at line {}: {:?}", line!(), e);
        }
        if let Err(e) = self.vcpu.run() {
            bail!("vcpu.run error at line {}: {:?}", line!(), e);
        }
        Ok(())
    }
}
