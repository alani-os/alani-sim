//! QEMU launch-plan contracts for simulated MVK boot.
//!
//! This module builds inspectable, dependency-free run plans. It does not spawn
//! QEMU; shell/process integration belongs to future host tooling once command
//! execution contracts are stabilized.

use crate::{
    validate_redaction, validate_sim_label, DataClass, RedactionState, SimError, SimResult,
    TraceContext, INVALID_SIM_ID, MAX_SIM_LABEL_LEN,
};

/// Maximum QEMU argument length.
pub const MAX_QEMU_ARG_LEN: usize = 256;

/// Maximum QEMU arguments in one run plan.
pub const MAX_QEMU_ARGS: usize = 32;

/// QEMU feature bit for console capture.
pub const QEMU_FEATURE_CONSOLE: u64 = 1 << 0;
/// QEMU feature bit for snapshot mode.
pub const QEMU_FEATURE_SNAPSHOT: u64 = 1 << 1;
/// QEMU feature bit for QMP monitor metadata.
pub const QEMU_FEATURE_QMP: u64 = 1 << 2;
/// QEMU feature bit for acceleration.
pub const QEMU_FEATURE_ACCELERATION: u64 = 1 << 3;

/// All QEMU feature bits known by this crate version.
pub const QEMU_KNOWN_FEATURES: u64 =
    QEMU_FEATURE_CONSOLE | QEMU_FEATURE_SNAPSHOT | QEMU_FEATURE_QMP | QEMU_FEATURE_ACCELERATION;

/// QEMU target architecture.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QemuTarget {
    /// x86_64 target.
    X86_64 = 1,
    /// RISC-V 64 target.
    Riscv64 = 2,
    /// AArch64 target.
    Aarch64 = 3,
}

impl QemuTarget {
    /// Stable target label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Riscv64 => "riscv64",
            Self::Aarch64 => "aarch64",
        }
    }

    /// QEMU executable name.
    pub const fn executable(self) -> &'static str {
        match self {
            Self::X86_64 => "qemu-system-x86_64",
            Self::Riscv64 => "qemu-system-riscv64",
            Self::Aarch64 => "qemu-system-aarch64",
        }
    }
}

/// Firmware kind.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FirmwareKind {
    /// BIOS/legacy firmware.
    Bios = 1,
    /// UEFI/OVMF firmware.
    Uefi = 2,
    /// Direct kernel load without firmware image.
    DirectKernel = 3,
}

impl FirmwareKind {
    /// Stable firmware label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Bios => "bios",
            Self::Uefi => "uefi",
            Self::DirectKernel => "direct_kernel",
        }
    }
}

/// Serial output mode.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QemuSerial {
    /// Disable serial capture.
    None = 0,
    /// Capture serial on stdio.
    Stdio = 1,
    /// Capture serial in a host log.
    File = 2,
    /// Use a virtual console.
    VirtioConsole = 3,
}

impl QemuSerial {
    /// Stable serial label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Stdio => "stdio",
            Self::File => "file",
            Self::VirtioConsole => "virtio_console",
        }
    }
}

/// QEMU machine profile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QemuMachine<'a> {
    /// Stable machine profile id.
    pub id: u64,
    /// Profile label.
    pub label: &'a str,
    /// QEMU target architecture.
    pub target: QemuTarget,
    /// Machine type label.
    pub machine: &'a str,
    /// CPU label.
    pub cpu: &'a str,
    /// Memory in MiB.
    pub memory_mib: u32,
    /// VCPU count.
    pub cpus: u8,
    /// Feature bits.
    pub features: u64,
}

impl<'a> QemuMachine<'a> {
    /// Creates a machine profile.
    pub const fn new(id: u64, label: &'a str, target: QemuTarget) -> Self {
        Self {
            id,
            label,
            target,
            machine: "virt",
            cpu: "max",
            memory_mib: 512,
            cpus: 1,
            features: QEMU_FEATURE_CONSOLE | QEMU_FEATURE_SNAPSHOT,
        }
    }

    /// Sets machine type.
    pub const fn with_machine(mut self, machine: &'a str) -> Self {
        self.machine = machine;
        self
    }

    /// Sets CPU label.
    pub const fn with_cpu(mut self, cpu: &'a str) -> Self {
        self.cpu = cpu;
        self
    }

    /// Sets memory and CPU counts.
    pub const fn with_resources(mut self, memory_mib: u32, cpus: u8) -> Self {
        self.memory_mib = memory_mib;
        self.cpus = cpus;
        self
    }

    /// Sets feature bits.
    pub const fn with_features(mut self, features: u64) -> Self {
        self.features = features;
        self
    }

    /// Validates machine metadata.
    pub fn validate(self) -> SimResult<()> {
        if self.id == INVALID_SIM_ID || self.memory_mib == 0 || self.cpus == 0 {
            return Err(SimError::InvalidQemuPlan);
        }
        validate_sim_label(self.label, MAX_SIM_LABEL_LEN)?;
        validate_sim_label(self.machine, MAX_QEMU_ARG_LEN)?;
        validate_sim_label(self.cpu, MAX_QEMU_ARG_LEN)?;
        if self.features & !QEMU_KNOWN_FEATURES != 0 {
            return Err(SimError::ReservedBits);
        }
        Ok(())
    }
}

/// Boot image metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BootImage<'a> {
    /// Kernel image path or artifact label.
    pub kernel: &'a str,
    /// Initrd path or artifact label.
    pub initrd: &'a str,
    /// Firmware image path or artifact label.
    pub firmware: &'a str,
    /// Boot manifest path or artifact label.
    pub manifest: &'a str,
    /// Firmware kind.
    pub firmware_kind: FirmwareKind,
    /// Kernel command line.
    pub kernel_args: &'a str,
}

impl<'a> BootImage<'a> {
    /// Creates boot image metadata.
    pub const fn new(kernel: &'a str, firmware_kind: FirmwareKind) -> Self {
        Self {
            kernel,
            initrd: "",
            firmware: "",
            manifest: "",
            firmware_kind,
            kernel_args: "console=ttyS0 audit=on",
        }
    }

    /// Sets initrd.
    pub const fn with_initrd(mut self, initrd: &'a str) -> Self {
        self.initrd = initrd;
        self
    }

    /// Sets firmware image.
    pub const fn with_firmware(mut self, firmware: &'a str) -> Self {
        self.firmware = firmware;
        self
    }

    /// Sets boot manifest.
    pub const fn with_manifest(mut self, manifest: &'a str) -> Self {
        self.manifest = manifest;
        self
    }

    /// Sets kernel args.
    pub const fn with_kernel_args(mut self, kernel_args: &'a str) -> Self {
        self.kernel_args = kernel_args;
        self
    }

    /// Validates boot image metadata.
    pub fn validate(self) -> SimResult<()> {
        validate_sim_label(self.kernel, MAX_QEMU_ARG_LEN)?;
        if !self.initrd.is_empty() {
            validate_sim_label(self.initrd, MAX_QEMU_ARG_LEN)?;
        }
        if !self.firmware.is_empty() {
            validate_sim_label(self.firmware, MAX_QEMU_ARG_LEN)?;
        }
        if !self.manifest.is_empty() {
            validate_sim_label(self.manifest, MAX_QEMU_ARG_LEN)?;
        }
        validate_sim_label(self.kernel_args, MAX_QEMU_ARG_LEN)?;
        if matches!(self.firmware_kind, FirmwareKind::Uefi) && self.firmware.is_empty() {
            return Err(SimError::InvalidQemuPlan);
        }
        Ok(())
    }
}

/// Console capture expectation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConsoleCapture<'a> {
    /// Serial mode.
    pub serial: QemuSerial,
    /// Expected boot marker.
    pub expected_marker: &'a str,
    /// Maximum captured bytes.
    pub max_bytes: u64,
    /// Data class.
    pub data_class: DataClass,
    /// Redaction state.
    pub redaction: RedactionState,
}

impl<'a> ConsoleCapture<'a> {
    /// Creates console capture metadata.
    pub const fn new(serial: QemuSerial, expected_marker: &'a str) -> Self {
        Self {
            serial,
            expected_marker,
            max_bytes: 128 * 1024,
            data_class: DataClass::Operational,
            redaction: RedactionState::Operational,
        }
    }

    /// Sets redaction metadata.
    pub const fn with_redaction(
        mut self,
        data_class: DataClass,
        redaction: RedactionState,
    ) -> Self {
        self.data_class = data_class;
        self.redaction = redaction;
        self
    }

    /// Validates console capture metadata.
    pub fn validate(self) -> SimResult<()> {
        if !matches!(self.serial, QemuSerial::None) {
            validate_sim_label(self.expected_marker, MAX_SIM_LABEL_LEN)?;
        }
        if self.max_bytes == 0 {
            return Err(SimError::InvalidQemuPlan);
        }
        validate_redaction(self.data_class, self.redaction)
    }
}

/// QEMU run lifecycle status.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QemuRunStatus {
    /// Run is planned but not started.
    Planned = 1,
    /// Run is executing.
    Running = 2,
    /// Run completed successfully.
    Passed = 3,
    /// Run failed.
    Failed = 4,
    /// Run timed out.
    TimedOut = 5,
}

impl QemuRunStatus {
    /// Stable status label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Running => "running",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::TimedOut => "timed_out",
        }
    }
}

/// QEMU run plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QemuRunPlan<'a, const N: usize> {
    /// Run identifier.
    pub run_id: u64,
    /// Run label.
    pub label: &'a str,
    /// Machine profile.
    pub machine: QemuMachine<'a>,
    /// Boot image.
    pub boot: BootImage<'a>,
    /// Console capture metadata.
    pub console: ConsoleCapture<'a>,
    /// Timeout in seconds.
    pub timeout_secs: u32,
    /// Run status.
    pub status: QemuRunStatus,
    /// Trace context.
    pub trace: TraceContext,
    extra_args: [Option<&'a str>; N],
    arg_count: usize,
}

impl<'a, const N: usize> QemuRunPlan<'a, N> {
    /// Creates a QEMU run plan.
    pub const fn new(
        run_id: u64,
        label: &'a str,
        machine: QemuMachine<'a>,
        boot: BootImage<'a>,
    ) -> Self {
        Self {
            run_id,
            label,
            machine,
            boot,
            console: ConsoleCapture::new(QemuSerial::Stdio, "alani"),
            timeout_secs: 30,
            status: QemuRunStatus::Planned,
            trace: TraceContext::EMPTY,
            extra_args: [None; N],
            arg_count: 0,
        }
    }

    /// Sets console capture metadata.
    pub const fn with_console(mut self, console: ConsoleCapture<'a>) -> Self {
        self.console = console;
        self
    }

    /// Sets timeout.
    pub const fn with_timeout(mut self, timeout_secs: u32) -> Self {
        self.timeout_secs = timeout_secs;
        self
    }

    /// Sets status.
    pub const fn with_status(mut self, status: QemuRunStatus) -> Self {
        self.status = status;
        self
    }

    /// Sets trace context.
    pub const fn with_trace(mut self, trace: TraceContext) -> Self {
        self.trace = trace;
        self
    }

    /// Adds an extra QEMU argument.
    pub fn add_arg(&mut self, arg: &'a str) -> SimResult<()> {
        if self.arg_count >= N || self.arg_count >= MAX_QEMU_ARGS {
            return Err(SimError::CapacityExceeded);
        }
        validate_sim_label(arg, MAX_QEMU_ARG_LEN)?;
        self.extra_args[self.arg_count] = Some(arg);
        self.arg_count += 1;
        Ok(())
    }

    /// Returns extra argument count.
    pub const fn arg_count(self) -> usize {
        self.arg_count
    }

    /// Returns extra argument by index.
    pub fn arg(self, index: usize) -> Option<&'a str> {
        if index >= self.arg_count {
            None
        } else {
            self.extra_args[index]
        }
    }

    /// Returns QEMU executable.
    pub const fn executable(self) -> &'static str {
        self.machine.target.executable()
    }

    /// Returns `true` when run failure should be audited.
    pub const fn requires_audit(self) -> bool {
        matches!(self.status, QemuRunStatus::Failed | QemuRunStatus::TimedOut)
    }

    /// Validates the run plan.
    pub fn validate(self) -> SimResult<()> {
        if self.run_id == INVALID_SIM_ID || self.timeout_secs == 0 {
            return Err(SimError::InvalidQemuPlan);
        }
        validate_sim_label(self.label, MAX_SIM_LABEL_LEN)?;
        self.machine.validate()?;
        self.boot.validate()?;
        self.console.validate()?;
        self.trace.validate()?;
        if self.arg_count > N || self.arg_count > MAX_QEMU_ARGS {
            return Err(SimError::InvalidQemuPlan);
        }
        let mut index = 0;
        while index < self.arg_count {
            let Some(arg) = self.extra_args[index] else {
                return Err(SimError::Internal);
            };
            validate_sim_label(arg, MAX_QEMU_ARG_LEN)?;
            index += 1;
        }
        Ok(())
    }
}

/// Module boundary descriptor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QemuDescriptor<'a> {
    /// Human-readable descriptor name.
    pub name: &'a str,
    /// Descriptor version.
    pub version: u32,
}

impl<'a> QemuDescriptor<'a> {
    /// Creates a QEMU descriptor.
    pub const fn new(name: &'a str, version: u32) -> Self {
        Self { name, version }
    }
}
