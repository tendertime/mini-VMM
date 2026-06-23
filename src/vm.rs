use kvm_ioctls::{Kvm, VmFd};

use crate::constants::MEMORY_SIZE;
use crate::cpu::Vcpu;
use crate::memory::VmMemory;

pub struct Vm {
    kvm: Kvm,
    vm_fd: VmFd,
    memory: VmMemory,
    vcpu: Vcpu,
}

impl Vm {
    pub fn new() -> Result<Self, std::io::Error> {
        let kvm = Kvm::new()?;

        let vm_fd = kvm.create_vm()?;

        let mut memory = VmMemory::new()?;
        unsafe {
            vm_fd.set_user_memory_region(kvm_bindings::kvm_userspace_memory_region {
                slot: 0,
                guest_phys_addr: 0,
                memory_size: MEMORY_SIZE as u64,
                userspace_addr: memory.ptr as u64,
                flags: 0,
            })?;
        }

        let vcpu_fd = vm_fd.create_vcpu(0)?;
        let vcpu = Vcpu::new(vcpu_fd);

        Ok(Self {
            kvm,
            vm_fd,
            memory,
            vcpu,
        })
    }

    pub fn load_code(&mut self, code: &[u8]) -> Result<(), std::io::Error> {
        self.memory.write(0, code)
    }

    pub fn run(&self) -> Result<(), std::io::Error> {
        self.vcpu.setup_registers()?;
        self.vcpu.run()
    }
}