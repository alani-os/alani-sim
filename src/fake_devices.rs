//! Fake devices and deterministic device-call contracts.
//!
//! Host-mode simulation uses fake devices for console, timers, block storage,
//! entropy, network, sensors, accelerators, memory, and audit storage.

use crate::{
    validate_redaction, validate_sim_label, DataClass, RedactionState, SimError, SimResult,
    TraceContext, INVALID_SIM_ID, MAX_SIM_LABEL_LEN,
};

/// Maximum fake devices in the host-mode registry.
pub const MAX_FAKE_DEVICES: usize = 32;

/// Maximum fake device call buffer length.
pub const MAX_DEVICE_CALL_LEN: u64 = 64 * 1024;

/// Open operation bit.
pub const DEVICE_OP_OPEN: u64 = 1 << 0;
/// Read operation bit.
pub const DEVICE_OP_READ: u64 = 1 << 1;
/// Write operation bit.
pub const DEVICE_OP_WRITE: u64 = 1 << 2;
/// Query/status operation bit.
pub const DEVICE_OP_QUERY: u64 = 1 << 3;
/// Reset operation bit.
pub const DEVICE_OP_RESET: u64 = 1 << 4;
/// Inference/accelerator operation bit.
pub const DEVICE_OP_INFER: u64 = 1 << 5;
/// Append evidence operation bit.
pub const DEVICE_OP_APPEND: u64 = 1 << 6;
/// Flush operation bit.
pub const DEVICE_OP_FLUSH: u64 = 1 << 7;

/// All fake device operations known by this crate version.
pub const KNOWN_DEVICE_OPS: u64 = DEVICE_OP_OPEN
    | DEVICE_OP_READ
    | DEVICE_OP_WRITE
    | DEVICE_OP_QUERY
    | DEVICE_OP_RESET
    | DEVICE_OP_INFER
    | DEVICE_OP_APPEND
    | DEVICE_OP_FLUSH;

/// Fake device class.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceClass {
    /// Console device.
    Console = 1,
    /// Timer device.
    Timer = 2,
    /// Block storage device.
    Block = 3,
    /// Entropy source.
    Entropy = 4,
    /// Simulated network device.
    NetworkSim = 5,
    /// Simulated sensor.
    SensorSim = 6,
    /// Cognitive accelerator.
    Accelerator = 7,
    /// Memory-backed fake device.
    Memory = 8,
    /// Audit storage device.
    AuditStorage = 9,
}

impl DeviceClass {
    /// Stable class label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Console => "console",
            Self::Timer => "timer",
            Self::Block => "block",
            Self::Entropy => "entropy",
            Self::NetworkSim => "network-sim",
            Self::SensorSim => "sensor-sim",
            Self::Accelerator => "accelerator",
            Self::Memory => "memory",
            Self::AuditStorage => "audit-storage",
        }
    }

    /// Default operations for the class.
    pub const fn default_operations(self) -> DeviceOperationSet {
        match self {
            Self::Console => DeviceOperationSet(DEVICE_OP_OPEN | DEVICE_OP_WRITE | DEVICE_OP_QUERY),
            Self::Timer => DeviceOperationSet(DEVICE_OP_OPEN | DEVICE_OP_QUERY | DEVICE_OP_RESET),
            Self::Block => DeviceOperationSet(
                DEVICE_OP_OPEN
                    | DEVICE_OP_READ
                    | DEVICE_OP_WRITE
                    | DEVICE_OP_QUERY
                    | DEVICE_OP_FLUSH,
            ),
            Self::Entropy => DeviceOperationSet(DEVICE_OP_OPEN | DEVICE_OP_READ | DEVICE_OP_QUERY),
            Self::NetworkSim => DeviceOperationSet(
                DEVICE_OP_OPEN | DEVICE_OP_READ | DEVICE_OP_WRITE | DEVICE_OP_QUERY,
            ),
            Self::SensorSim => {
                DeviceOperationSet(DEVICE_OP_OPEN | DEVICE_OP_READ | DEVICE_OP_QUERY)
            }
            Self::Accelerator => {
                DeviceOperationSet(DEVICE_OP_OPEN | DEVICE_OP_INFER | DEVICE_OP_QUERY)
            }
            Self::Memory => DeviceOperationSet(
                DEVICE_OP_OPEN | DEVICE_OP_READ | DEVICE_OP_WRITE | DEVICE_OP_QUERY,
            ),
            Self::AuditStorage => DeviceOperationSet(
                DEVICE_OP_OPEN | DEVICE_OP_APPEND | DEVICE_OP_FLUSH | DEVICE_OP_QUERY,
            ),
        }
    }

    /// Returns `true` when operations should be audited.
    pub const fn requires_audit(self) -> bool {
        matches!(
            self,
            Self::Block | Self::NetworkSim | Self::Accelerator | Self::Memory | Self::AuditStorage
        )
    }
}

/// Fake device operation.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceOperation {
    /// Open the device.
    Open = 0,
    /// Read from the device.
    Read = 1,
    /// Write to the device.
    Write = 2,
    /// Query status.
    Query = 3,
    /// Reset device.
    Reset = 4,
    /// Run accelerator inference.
    Infer = 5,
    /// Append audit evidence.
    Append = 6,
    /// Flush buffered state.
    Flush = 7,
}

impl DeviceOperation {
    /// Returns operation bit.
    pub const fn bit(self) -> u64 {
        1u64 << (self as u8)
    }

    /// Stable operation label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Read => "read",
            Self::Write => "write",
            Self::Query => "query",
            Self::Reset => "reset",
            Self::Infer => "infer",
            Self::Append => "append",
            Self::Flush => "flush",
        }
    }
}

/// Fake device operation bitset.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DeviceOperationSet(pub u64);

impl DeviceOperationSet {
    /// Empty operation set.
    pub const EMPTY: Self = Self(0);
    /// All known operations.
    pub const ALL: Self = Self(KNOWN_DEVICE_OPS);

    /// Creates a set from raw bits.
    pub const fn from_bits(bits: u64) -> SimResult<Self> {
        if bits & !KNOWN_DEVICE_OPS != 0 {
            Err(SimError::ReservedBits)
        } else {
            Ok(Self(bits))
        }
    }

    /// Creates a singleton set.
    pub const fn single(operation: DeviceOperation) -> Self {
        Self(operation.bit())
    }

    /// Returns raw bits.
    pub const fn bits(self) -> u64 {
        self.0
    }

    /// Returns `true` when no operations are present.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` when operation is supported.
    pub const fn contains(self, operation: DeviceOperation) -> bool {
        self.0 & operation.bit() != 0
    }

    /// Combines two operation sets.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Validates operation bits.
    pub const fn validate(self) -> SimResult<()> {
        if self.0 & !KNOWN_DEVICE_OPS != 0 {
            Err(SimError::ReservedBits)
        } else {
            Ok(())
        }
    }
}

/// Fake device lifecycle state.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceState {
    /// Device has been discovered.
    Discovered = 1,
    /// Device is registered.
    Registered = 2,
    /// Device is configured.
    Configured = 3,
    /// Device is open.
    Open = 4,
    /// Device is suspended.
    Suspended = 5,
    /// Device is removed.
    Removed = 6,
    /// Device faulted.
    Faulted = 7,
}

impl DeviceState {
    /// Stable state label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Discovered => "discovered",
            Self::Registered => "registered",
            Self::Configured => "configured",
            Self::Open => "open",
            Self::Suspended => "suspended",
            Self::Removed => "removed",
            Self::Faulted => "faulted",
        }
    }

    /// Returns `true` when an open call may proceed.
    pub const fn allows_open(self) -> bool {
        matches!(self, Self::Registered | Self::Configured)
    }

    /// Returns `true` when non-open calls may proceed.
    pub const fn allows_operate(self) -> bool {
        matches!(self, Self::Open)
    }
}

/// Fake device operation status.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FakeDeviceStatus {
    /// Operation succeeded.
    Ok = 1,
    /// Device is busy.
    Busy = 2,
    /// Device is not ready.
    NotReady = 3,
    /// Operation is unsupported.
    Unsupported = 4,
    /// Device faulted.
    Fault = 5,
}

impl FakeDeviceStatus {
    /// Stable status label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Busy => "busy",
            Self::NotReady => "not_ready",
            Self::Unsupported => "unsupported",
            Self::Fault => "fault",
        }
    }
}

/// Fake device fault metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceFault<'a> {
    /// Fault code.
    pub code: u32,
    /// Fault reason label.
    pub reason: &'a str,
    /// Whether the fault should stop the simulation.
    pub fatal: bool,
}

impl<'a> DeviceFault<'a> {
    /// Creates a fake device fault.
    pub const fn new(code: u32, reason: &'a str, fatal: bool) -> Self {
        Self {
            code,
            reason,
            fatal,
        }
    }

    /// Validates fault metadata.
    pub fn validate(self) -> SimResult<()> {
        if self.code == 0 {
            return Err(SimError::InvalidDevice);
        }
        validate_sim_label(self.reason, MAX_SIM_LABEL_LEN)
    }
}

/// Fake device descriptor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FakeDeviceDescriptor<'a> {
    /// Stable device id.
    pub id: u64,
    /// Device name.
    pub name: &'a str,
    /// Device class.
    pub class: DeviceClass,
    /// Supported operations.
    pub operations: DeviceOperationSet,
    /// Device state.
    pub state: DeviceState,
    /// Deterministic latency in ticks.
    pub latency_ticks: u32,
    /// Maximum call buffer length.
    pub max_call_len: u64,
    /// Optional injected fault.
    pub fault: Option<DeviceFault<'a>>,
    /// Whether operations should be audited.
    pub audit_required: bool,
}

impl<'a> FakeDeviceDescriptor<'a> {
    /// Creates a fake device descriptor with class defaults.
    pub const fn new(id: u64, name: &'a str, class: DeviceClass) -> Self {
        Self {
            id,
            name,
            class,
            operations: class.default_operations(),
            state: DeviceState::Registered,
            latency_ticks: 1,
            max_call_len: MAX_DEVICE_CALL_LEN,
            fault: None,
            audit_required: class.requires_audit(),
        }
    }

    /// Sets lifecycle state.
    pub const fn with_state(mut self, state: DeviceState) -> Self {
        self.state = state;
        self
    }

    /// Sets supported operations.
    pub const fn with_operations(mut self, operations: DeviceOperationSet) -> Self {
        self.operations = operations;
        self
    }

    /// Sets deterministic latency.
    pub const fn with_latency(mut self, latency_ticks: u32) -> Self {
        self.latency_ticks = latency_ticks;
        self
    }

    /// Injects a fault.
    pub const fn with_fault(mut self, fault: DeviceFault<'a>) -> Self {
        self.fault = Some(fault);
        self.state = DeviceState::Faulted;
        self
    }

    /// Validates descriptor metadata.
    pub fn validate(self) -> SimResult<()> {
        if self.id == INVALID_SIM_ID {
            return Err(SimError::InvalidDevice);
        }
        validate_sim_label(self.name, MAX_SIM_LABEL_LEN)?;
        self.operations.validate()?;
        if self.operations.is_empty() {
            return Err(SimError::InvalidDevice);
        }
        if self.latency_ticks == 0
            || self.max_call_len == 0
            || self.max_call_len > MAX_DEVICE_CALL_LEN
        {
            return Err(SimError::InvalidDevice);
        }
        if let Some(fault) = self.fault {
            fault.validate()?;
        }
        if matches!(self.state, DeviceState::Removed) {
            return Err(SimError::DeviceUnavailable);
        }
        Ok(())
    }

    /// Returns `true` when operation is supported by this descriptor.
    pub const fn supports(self, operation: DeviceOperation) -> bool {
        self.operations.contains(operation)
    }
}

/// Fake device call envelope.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceCall<'a> {
    /// Target device id.
    pub device_id: u64,
    /// Operation.
    pub operation: DeviceOperation,
    /// Input buffer length.
    pub input_len: u64,
    /// Output buffer length.
    pub output_len: u64,
    /// Call label.
    pub label: &'a str,
    /// Trace context.
    pub trace: TraceContext,
    /// Payload data class.
    pub data_class: DataClass,
    /// Redaction state.
    pub redaction: RedactionState,
}

impl<'a> DeviceCall<'a> {
    /// Creates a fake device call.
    pub const fn new(device_id: u64, operation: DeviceOperation, label: &'a str) -> Self {
        Self {
            device_id,
            operation,
            input_len: 0,
            output_len: 0,
            label,
            trace: TraceContext::EMPTY,
            data_class: DataClass::Operational,
            redaction: RedactionState::Operational,
        }
    }

    /// Sets input and output lengths.
    pub const fn with_lengths(mut self, input_len: u64, output_len: u64) -> Self {
        self.input_len = input_len;
        self.output_len = output_len;
        self
    }

    /// Sets trace context.
    pub const fn with_trace(mut self, trace: TraceContext) -> Self {
        self.trace = trace;
        self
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

    /// Validates call metadata.
    pub fn validate(self) -> SimResult<()> {
        if self.device_id == INVALID_SIM_ID {
            return Err(SimError::InvalidDevice);
        }
        validate_sim_label(self.label, MAX_SIM_LABEL_LEN)?;
        if self.input_len > MAX_DEVICE_CALL_LEN || self.output_len > MAX_DEVICE_CALL_LEN {
            return Err(SimError::BufferTooLarge);
        }
        self.trace.validate()?;
        validate_redaction(self.data_class, self.redaction)
    }
}

/// Fake device call result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceCallResult<'a> {
    /// Device id.
    pub device_id: u64,
    /// Operation.
    pub operation: DeviceOperation,
    /// Status.
    pub status: FakeDeviceStatus,
    /// Bytes written to output or consumed from input.
    pub bytes: u64,
    /// Latency in ticks.
    pub latency_ticks: u32,
    /// Reason label.
    pub reason: &'a str,
    /// Whether audit evidence should be emitted.
    pub audit_required: bool,
}

impl<'a> DeviceCallResult<'a> {
    /// Creates a call result.
    pub const fn new(
        device_id: u64,
        operation: DeviceOperation,
        status: FakeDeviceStatus,
        bytes: u64,
        latency_ticks: u32,
        reason: &'a str,
        audit_required: bool,
    ) -> Self {
        Self {
            device_id,
            operation,
            status,
            bytes,
            latency_ticks,
            reason,
            audit_required,
        }
    }

    /// Returns `true` when operation succeeded.
    pub const fn is_ok(self) -> bool {
        matches!(self.status, FakeDeviceStatus::Ok)
    }
}

/// Fixed-capacity fake device registry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FakeDeviceRegistry<'a, const N: usize> {
    devices: [Option<FakeDeviceDescriptor<'a>>; N],
    len: usize,
}

impl<'a, const N: usize> FakeDeviceRegistry<'a, N> {
    /// Creates an empty registry.
    pub const fn new() -> Self {
        Self {
            devices: [None; N],
            len: 0,
        }
    }

    /// Returns device count.
    pub const fn len(self) -> usize {
        self.len
    }

    /// Returns `true` when no devices are registered.
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }

    /// Registers a fake device.
    pub fn register(&mut self, descriptor: FakeDeviceDescriptor<'a>) -> SimResult<()> {
        if self.len >= N || self.len >= MAX_FAKE_DEVICES {
            return Err(SimError::CapacityExceeded);
        }
        descriptor.validate()?;
        if self.find(descriptor.id).is_some() {
            return Err(SimError::Duplicate);
        }
        self.devices[self.len] = Some(descriptor);
        self.len += 1;
        Ok(())
    }

    /// Finds a fake device.
    pub fn find(self, id: u64) -> Option<FakeDeviceDescriptor<'a>> {
        let mut index = 0;
        while index < self.len {
            if let Some(device) = self.devices[index] {
                if device.id == id {
                    return Some(device);
                }
            }
            index += 1;
        }
        None
    }

    /// Executes a deterministic fake-device call.
    pub fn call(self, call: DeviceCall<'a>) -> SimResult<DeviceCallResult<'a>> {
        call.validate()?;
        let Some(device) = self.find(call.device_id) else {
            return Err(SimError::DeviceNotFound);
        };
        device.validate()?;
        if let Some(fault) = device.fault {
            return Ok(DeviceCallResult::new(
                device.id,
                call.operation,
                FakeDeviceStatus::Fault,
                0,
                device.latency_ticks,
                fault.reason,
                true,
            ));
        }
        if !device.supports(call.operation) {
            return Ok(DeviceCallResult::new(
                device.id,
                call.operation,
                FakeDeviceStatus::Unsupported,
                0,
                device.latency_ticks,
                "unsupported_operation",
                device.audit_required,
            ));
        }
        if matches!(call.operation, DeviceOperation::Open) {
            if !device.state.allows_open() {
                return Err(SimError::DeviceUnavailable);
            }
        } else if !device.state.allows_operate() {
            return Err(SimError::DeviceUnavailable);
        }

        let bytes = match call.operation {
            DeviceOperation::Read | DeviceOperation::Query | DeviceOperation::Infer => {
                call.output_len
            }
            DeviceOperation::Write | DeviceOperation::Append => call.input_len,
            DeviceOperation::Open | DeviceOperation::Reset | DeviceOperation::Flush => 0,
        };
        Ok(DeviceCallResult::new(
            device.id,
            call.operation,
            FakeDeviceStatus::Ok,
            bytes,
            device.latency_ticks,
            "ok",
            device.audit_required || device.class.requires_audit(),
        ))
    }
}

impl<'a, const N: usize> Default for FakeDeviceRegistry<'a, N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Module boundary descriptor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FakeDevicesDescriptor<'a> {
    /// Human-readable descriptor name.
    pub name: &'a str,
    /// Descriptor version.
    pub version: u32,
}

impl<'a> FakeDevicesDescriptor<'a> {
    /// Creates a fake-devices descriptor.
    pub const fn new(name: &'a str, version: u32) -> Self {
        Self { name, version }
    }
}
