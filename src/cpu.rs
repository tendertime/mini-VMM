use kvm_bindings::{kvm_regs, kvm_sregs};
use kvm_ioctls::VcpuFd;

use crate::constants::BOOT_ADDRESS;

pub struct Vcpu {
    fd: VcpuFd,
}

impl Vcpu {
    pub fn new(fd: VcpuFd) -> Self {
        Self { fd }
    }

    pub fn setup_registers(&self) -> Result<(), std::io::Error> {
        let mut sregs = self.fd.get_sregs()?;

        sregs.cs.base = 0;
        sregs.cs.selector = 0;
        sregs.cs.rpl = 0;
        sregs.cs.type_ = 11;
        sregs.cs.present = 1;
        sregs.cs.l = 1;
        sregs.cs.d = 0;
        sregs.cs.g = 1;

        sregs.ds.base = 0;
        sregs.ds.selector = 0;
        sregs.es.base = 0;
        sregs.es.selector = 0;
        sregs.ss.base = 0;
        sregs.ss.selector = 0;
        sregs.fs.base = 0;
        sregs.fs.selector = 0;
        sregs.gs.base = 0;
        sregs.gs.selector = 0;

        sregs.cr0 |= 1;
        sregs.cr4 |= 1 << 5;
        sregs.efer |= 1 << 8;

        self.fd.set_sregs(&sregs)?;

        let mut regs = kvm_regs {
            rip: BOOT_ADDRESS,
            rflags: 0x2,
            ..Default::default()
        };

        self.fd.set_regs(&regs)?;

        Ok(())
    }

    pub fn run(&self) -> Result<(), std::io::Error> {
        let mut run = self.fd.run()?;

        loop {
            match run.exit_reason {
                kvm_bindings::KVM_EXIT_HLT => {
                    println!("VCPU exited with HLT");
                    break;
                }
                kvm_bindings::KVM_EXIT_IO => {
                    let io = unsafe { &run.exit_reason.io };
                    let port = io.port;
                    let data = unsafe { &run.exit_reason.data };

                    println!("I/O port access: port={:#x}, direction={}", port, io.direction);

                    if io.direction == 1 {
                        let byte = data[0];
                        print!("{}", byte as char);
                    }

                    run = self.fd.run()?;
                }
                kvm_bindings::KVM_EXIT_INTERNAL_ERROR => {
                    eprintln!("VCPU internal error");
                    break;
                }
                _ => {
                    println!("Unhandled exit reason: {:?}", run.exit_reason);
                    break;
                }
            }
        }

        Ok(())
    }
}