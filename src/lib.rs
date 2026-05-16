#![cfg_attr(not(feature = "std"), no_std)]

//! Dependency-free simulation contracts for the Alani MVK.
//!
//! `alani-sim` owns host-side simulation, deterministic replay metadata,
//! fake-device descriptors, scenario fixtures, and QEMU launch planning. Real
//! platform, device, storage, network, observability, and boot integrations are
//! represented by stable public contracts once sibling repositories are wired.

pub mod determinism;
pub mod fake_devices;
pub mod fixtures;
pub mod qemu;

pub use determinism::{
    DeterminismDescriptor, DeterministicRng, ReplayEvent, ReplayEventKind, ReplayLog, SimClock,
    SimInstant, SimStepId, MAX_REPLAY_EVENTS,
};
pub use fake_devices::{
    DeviceCall, DeviceCallResult, DeviceClass, DeviceFault, DeviceOperation, DeviceOperationSet,
    DeviceState, FakeDeviceDescriptor, FakeDeviceRegistry, FakeDeviceStatus, FakeDevicesDescriptor,
    DEVICE_OP_APPEND, DEVICE_OP_FLUSH, DEVICE_OP_INFER, DEVICE_OP_OPEN, DEVICE_OP_QUERY,
    DEVICE_OP_READ, DEVICE_OP_RESET, DEVICE_OP_WRITE, KNOWN_DEVICE_OPS, MAX_FAKE_DEVICES,
};
pub use fixtures::{
    BootMilestone, FixtureExpectation, FixtureKind, FixtureStep, FixturesDescriptor,
    ScenarioStatus, SimFixture, SimFixtureSet, SimScenario, MAX_FIXTURE_LABEL_LEN,
    MAX_FIXTURE_STEPS,
};
pub use qemu::{
    BootImage, ConsoleCapture, FirmwareKind, QemuDescriptor, QemuMachine, QemuRunPlan,
    QemuRunStatus, QemuSerial, QemuTarget, MAX_QEMU_ARG_LEN, QEMU_FEATURE_ACCELERATION,
    QEMU_FEATURE_CONSOLE, QEMU_FEATURE_QMP, QEMU_FEATURE_SNAPSHOT, QEMU_KNOWN_FEATURES,
};

/// Repository name.
pub const REPOSITORY: &str = "alani-sim";

/// Crate version.
pub const VERSION: &str = "0.1.0";

/// Public module names exposed by this crate.
pub const MODULES: &[&str] = &["qemu", "fake_devices", "determinism", "fixtures"];

/// Feature bit for deterministic clock and replay contracts.
pub const SIM_FEATURE_DETERMINISM: u64 = 1 << 0;
/// Feature bit for fake-device descriptors and registry.
pub const SIM_FEATURE_FAKE_DEVICES: u64 = 1 << 1;
/// Feature bit for scenario and fixture metadata.
pub const SIM_FEATURE_FIXTURES: u64 = 1 << 2;
/// Feature bit for QEMU run-plan construction.
pub const SIM_FEATURE_QEMU: u64 = 1 << 3;
/// Feature bit for audit/trace metadata.
pub const SIM_FEATURE_AUDIT_TRACE: u64 = 1 << 4;

/// All simulator feature bits known by this crate version.
pub const SIM_KNOWN_FEATURES: u64 = SIM_FEATURE_DETERMINISM
    | SIM_FEATURE_FAKE_DEVICES
    | SIM_FEATURE_FIXTURES
    | SIM_FEATURE_QEMU
    | SIM_FEATURE_AUDIT_TRACE;

/// Maximum generic simulation label length.
pub const MAX_SIM_LABEL_LEN: usize = 128;

/// Invalid simulation identifier.
pub const INVALID_SIM_ID: u64 = 0;

/// Result alias used by simulation validation APIs.
pub type SimResult<T> = Result<T, SimError>;

/// Error taxonomy for simulator fixtures, fake devices, replay, and QEMU plans.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SimError {
    /// A required field was empty or omitted.
    MissingField,
    /// A bounded string field exceeded its documented limit.
    FieldTooLong,
    /// Reserved feature, flag, operation, or device bits were supplied.
    ReservedBits,
    /// Deterministic seed, clock, or replay metadata was invalid.
    InvalidDeterminism,
    /// Replay events were missing, unordered, or inconsistent.
    InvalidReplay,
    /// Fake-device descriptor or call metadata was invalid.
    InvalidDevice,
    /// Requested fake device was not found.
    DeviceNotFound,
    /// Duplicate fake-device or fixture identifier.
    Duplicate,
    /// Requested operation is unsupported.
    UnsupportedOperation,
    /// Device is not in a state that permits the operation.
    DeviceUnavailable,
    /// Input or output buffer exceeded simulation bounds.
    BufferTooLarge,
    /// Fixture or scenario metadata was invalid.
    InvalidFixture,
    /// QEMU target, image, or run plan was invalid.
    InvalidQemuPlan,
    /// Fixed-capacity collection is full.
    CapacityExceeded,
    /// Trace identifiers were malformed.
    InvalidTrace,
    /// Data classification and redaction state are incompatible.
    InvalidRedaction,
    /// Simulated run failed or faulted.
    RunFailed,
    /// Internal invariant failed.
    Internal,
}

impl SimError {
    /// Stable reason label for diagnostics, audit records, and tests.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::MissingField => "missing_field",
            Self::FieldTooLong => "field_too_long",
            Self::ReservedBits => "reserved_bits",
            Self::InvalidDeterminism => "invalid_determinism",
            Self::InvalidReplay => "invalid_replay",
            Self::InvalidDevice => "invalid_device",
            Self::DeviceNotFound => "device_not_found",
            Self::Duplicate => "duplicate",
            Self::UnsupportedOperation => "unsupported_operation",
            Self::DeviceUnavailable => "device_unavailable",
            Self::BufferTooLarge => "buffer_too_large",
            Self::InvalidFixture => "invalid_fixture",
            Self::InvalidQemuPlan => "invalid_qemu_plan",
            Self::CapacityExceeded => "capacity_exceeded",
            Self::InvalidTrace => "invalid_trace",
            Self::InvalidRedaction => "invalid_redaction",
            Self::RunFailed => "run_failed",
            Self::Internal => "internal",
        }
    }

    /// Returns `true` when this error represents a fail-closed trust boundary.
    pub const fn is_security_relevant(self) -> bool {
        matches!(
            self,
            Self::ReservedBits
                | Self::InvalidReplay
                | Self::InvalidDevice
                | Self::UnsupportedOperation
                | Self::DeviceUnavailable
                | Self::BufferTooLarge
                | Self::InvalidFixture
                | Self::InvalidQemuPlan
                | Self::InvalidTrace
                | Self::InvalidRedaction
                | Self::RunFailed
        )
    }
}

/// Implementation maturity marker for generated repository metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComponentStatus {
    /// API is present as a draft skeleton.
    Draft,
    /// API is implemented enough for host-mode experimentation.
    Experimental,
    /// API is compatible and stable.
    Stable,
}

/// Stable component identity record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComponentInfo {
    /// Repository name.
    pub repository: &'static str,
    /// Crate version.
    pub version: &'static str,
    /// Current implementation status.
    pub status: ComponentStatus,
}

/// Returns stable component identity metadata.
pub const fn component_info() -> ComponentInfo {
    ComponentInfo {
        repository: REPOSITORY,
        version: VERSION,
        status: ComponentStatus::Experimental,
    }
}

/// Returns the repository name.
pub const fn repository_name() -> &'static str {
    REPOSITORY
}

/// Returns public module names.
pub fn module_names() -> &'static [&'static str] {
    MODULES
}

/// Stable trace context copied from observability/syscall layers when present.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TraceContext {
    /// Trace identifier shared across component boundaries.
    pub trace_id: u64,
    /// Current span identifier.
    pub span_id: u64,
}

impl TraceContext {
    /// Empty trace context used when no trace is available.
    pub const EMPTY: Self = Self {
        trace_id: 0,
        span_id: 0,
    };

    /// Creates a trace context from stable identifiers.
    pub const fn new(trace_id: u64, span_id: u64) -> Self {
        Self { trace_id, span_id }
    }

    /// Returns `true` when both trace and span identifiers are present.
    pub const fn is_present(self) -> bool {
        self.trace_id != 0 && self.span_id != 0
    }

    /// Validates that trace identifiers are both present or both absent.
    pub const fn validate(self) -> SimResult<()> {
        if (self.trace_id == 0) != (self.span_id == 0) {
            Err(SimError::InvalidTrace)
        } else {
            Ok(())
        }
    }
}

/// Data sensitivity classification for simulator diagnostics.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DataClass {
    /// Public metadata.
    Public = 0,
    /// Operational metadata suitable for trusted operators.
    Operational = 1,
    /// Sensitive metadata requiring redaction before broad export.
    Sensitive = 2,
    /// Secret metadata that must never be exported in raw form.
    Secret = 3,
}

impl DataClass {
    /// Stable data class label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Operational => "operational",
            Self::Sensitive => "sensitive",
            Self::Secret => "secret",
        }
    }

    /// Returns `true` when broad diagnostics require redaction.
    pub const fn requires_redaction(self) -> bool {
        matches!(self, Self::Sensitive | Self::Secret)
    }
}

/// Redaction state for simulator diagnostics.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RedactionState {
    /// Public metadata.
    Public = 0,
    /// Operational metadata.
    Operational = 1,
    /// Sensitive fields were redacted.
    SensitiveRedacted = 2,
    /// Secret fields were redacted.
    SecretRedacted = 3,
    /// Sensitive fields are present and must not be exported broadly.
    UnredactedSensitive = 4,
}

impl RedactionState {
    /// Stable redaction label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Operational => "operational",
            Self::SensitiveRedacted => "sensitive_redacted",
            Self::SecretRedacted => "secret_redacted",
            Self::UnredactedSensitive => "unredacted_sensitive",
        }
    }
}

/// Validates that data class and redaction state are compatible.
pub const fn validate_redaction(data_class: DataClass, redaction: RedactionState) -> SimResult<()> {
    match data_class {
        DataClass::Public => {
            if matches!(redaction, RedactionState::Public) {
                Ok(())
            } else {
                Err(SimError::InvalidRedaction)
            }
        }
        DataClass::Operational => {
            if matches!(
                redaction,
                RedactionState::Operational | RedactionState::Public
            ) {
                Ok(())
            } else {
                Err(SimError::InvalidRedaction)
            }
        }
        DataClass::Sensitive => {
            if matches!(redaction, RedactionState::SensitiveRedacted) {
                Ok(())
            } else {
                Err(SimError::InvalidRedaction)
            }
        }
        DataClass::Secret => {
            if matches!(redaction, RedactionState::SecretRedacted) {
                Ok(())
            } else {
                Err(SimError::InvalidRedaction)
            }
        }
    }
}

/// Validates a simulation label.
pub const fn validate_sim_label(label: &str, max_len: usize) -> SimResult<()> {
    if label.is_empty() {
        return Err(SimError::MissingField);
    }
    if label.len() > max_len {
        return Err(SimError::FieldTooLong);
    }
    Ok(())
}

/// Compact root view of the simulator crate contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SimCatalog {
    /// Repository name.
    pub repository: &'static str,
    /// Crate version.
    pub version: &'static str,
    /// Feature bitmap.
    pub features: u64,
    /// Public module count.
    pub module_count: usize,
    /// Maximum generic simulator label length.
    pub max_label_len: usize,
}

impl SimCatalog {
    /// Current simulator catalog.
    pub const CURRENT: Self = Self {
        repository: REPOSITORY,
        version: VERSION,
        features: SIM_KNOWN_FEATURES,
        module_count: MODULES.len(),
        max_label_len: MAX_SIM_LABEL_LEN,
    };

    /// Returns the current simulator catalog.
    pub const fn current() -> Self {
        Self::CURRENT
    }

    /// Validates catalog metadata.
    pub const fn validate(self) -> SimResult<()> {
        if self.repository.is_empty() || self.version.is_empty() {
            return Err(SimError::MissingField);
        }
        if self.features & !SIM_KNOWN_FEATURES != 0 {
            return Err(SimError::ReservedBits);
        }
        if self.module_count != MODULES.len() || self.max_label_len == 0 {
            return Err(SimError::InvalidFixture);
        }
        Ok(())
    }
}

/// Current simulator catalog.
pub const SIM_CATALOG: SimCatalog = SimCatalog::CURRENT;

/// Returns the current simulator catalog.
pub const fn sim_catalog() -> SimCatalog {
    SimCatalog::CURRENT
}
