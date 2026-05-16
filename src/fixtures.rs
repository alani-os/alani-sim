//! Simulation scenario fixtures and MVK milestone expectations.
//!
//! Fixtures describe deterministic host-mode scenarios before real hardware,
//! QEMU, storage, network, observability, and boot crates are wired together.

use crate::determinism::{ReplayEventKind, SimClock};
use crate::fake_devices::{DeviceClass, FakeDeviceDescriptor};
use crate::{
    validate_redaction, validate_sim_label, DataClass, RedactionState, SimError, SimResult,
    TraceContext, INVALID_SIM_ID,
};

/// Maximum fixture/scenario label length.
pub const MAX_FIXTURE_LABEL_LEN: usize = 128;

/// Maximum steps in one host-mode scenario.
pub const MAX_FIXTURE_STEPS: usize = 32;

/// Fixture kind.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FixtureKind {
    /// Boot-only fixture.
    Boot = 1,
    /// Device model fixture.
    Device = 2,
    /// Storage fixture.
    Storage = 3,
    /// Network fixture.
    Network = 4,
    /// Runtime or init fixture.
    Runtime = 5,
    /// Cognitive/mock inference fixture.
    Cognition = 6,
    /// Audit/observability fixture.
    Audit = 7,
    /// Full MVK smoke fixture.
    MvkSmoke = 8,
}

impl FixtureKind {
    /// Stable fixture-kind label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Boot => "boot",
            Self::Device => "device",
            Self::Storage => "storage",
            Self::Network => "network",
            Self::Runtime => "runtime",
            Self::Cognition => "cognition",
            Self::Audit => "audit",
            Self::MvkSmoke => "mvk_smoke",
        }
    }

    /// Returns default replay event kind for the fixture.
    pub const fn default_event_kind(self) -> ReplayEventKind {
        match self {
            Self::Boot | Self::MvkSmoke => ReplayEventKind::BootMilestone,
            Self::Device | Self::Cognition => ReplayEventKind::DeviceCall,
            Self::Storage => ReplayEventKind::StorageIo,
            Self::Network => ReplayEventKind::NetworkPacket,
            Self::Runtime => ReplayEventKind::RunComplete,
            Self::Audit => ReplayEventKind::Evidence,
        }
    }
}

/// MVK boot milestone.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BootMilestone {
    /// Firmware entered simulator.
    FirmwareEntry = 1,
    /// Boot manifest was parsed.
    ManifestLoaded = 2,
    /// Kernel image was located.
    KernelLoaded = 3,
    /// Policy/config bundle was handed off.
    PolicyHandoff = 4,
    /// Kernel init started.
    KernelInit = 5,
    /// Runtime/init service started.
    RuntimeStarted = 6,
    /// Terminal/userspace demo started.
    TerminalReady = 7,
    /// Audit verification completed.
    AuditVerified = 8,
}

impl BootMilestone {
    /// Stable milestone label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::FirmwareEntry => "firmware_entry",
            Self::ManifestLoaded => "manifest_loaded",
            Self::KernelLoaded => "kernel_loaded",
            Self::PolicyHandoff => "policy_handoff",
            Self::KernelInit => "kernel_init",
            Self::RuntimeStarted => "runtime_started",
            Self::TerminalReady => "terminal_ready",
            Self::AuditVerified => "audit_verified",
        }
    }
}

/// Scenario lifecycle status.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScenarioStatus {
    /// Scenario is defined but not run.
    Planned = 1,
    /// Scenario is running.
    Running = 2,
    /// Scenario passed expectations.
    Passed = 3,
    /// Scenario failed expectations.
    Failed = 4,
    /// Scenario was skipped.
    Skipped = 5,
}

impl ScenarioStatus {
    /// Stable status label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::Running => "running",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }
}

/// Expected evidence for a fixture step.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureExpectation<'a> {
    /// Expected event kind.
    pub event_kind: ReplayEventKind,
    /// Expected label.
    pub label: &'a str,
    /// Whether this expectation must be audited.
    pub audit_required: bool,
}

impl<'a> FixtureExpectation<'a> {
    /// Creates an expectation.
    pub const fn new(event_kind: ReplayEventKind, label: &'a str) -> Self {
        Self {
            event_kind,
            label,
            audit_required: event_kind.requires_audit(),
        }
    }

    /// Sets audit requirement.
    pub const fn with_audit_required(mut self, audit_required: bool) -> Self {
        self.audit_required = audit_required;
        self
    }

    /// Validates expectation metadata.
    pub fn validate(self) -> SimResult<()> {
        validate_sim_label(self.label, MAX_FIXTURE_LABEL_LEN)
    }
}

/// One fixture step.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FixtureStep<'a> {
    /// Stable step id.
    pub id: u64,
    /// Step label.
    pub label: &'a str,
    /// Fixture kind.
    pub kind: FixtureKind,
    /// Optional boot milestone.
    pub milestone: Option<BootMilestone>,
    /// Expected evidence.
    pub expectation: FixtureExpectation<'a>,
    /// Deterministic timeout in ticks.
    pub timeout_ticks: u64,
}

impl<'a> FixtureStep<'a> {
    /// Creates a fixture step.
    pub const fn new(id: u64, label: &'a str, kind: FixtureKind) -> Self {
        Self {
            id,
            label,
            kind,
            milestone: None,
            expectation: FixtureExpectation::new(kind.default_event_kind(), label),
            timeout_ticks: 1,
        }
    }

    /// Sets boot milestone.
    pub const fn with_milestone(mut self, milestone: BootMilestone) -> Self {
        self.milestone = Some(milestone);
        self.expectation =
            FixtureExpectation::new(ReplayEventKind::BootMilestone, milestone.label());
        self
    }

    /// Sets expectation.
    pub const fn with_expectation(mut self, expectation: FixtureExpectation<'a>) -> Self {
        self.expectation = expectation;
        self
    }

    /// Sets timeout.
    pub const fn with_timeout(mut self, timeout_ticks: u64) -> Self {
        self.timeout_ticks = timeout_ticks;
        self
    }

    /// Validates step metadata.
    pub fn validate(self) -> SimResult<()> {
        if self.id == INVALID_SIM_ID || self.timeout_ticks == 0 {
            return Err(SimError::InvalidFixture);
        }
        validate_sim_label(self.label, MAX_FIXTURE_LABEL_LEN)?;
        self.expectation.validate()
    }
}

/// Simulation fixture metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SimFixture<'a> {
    /// Stable fixture id.
    pub id: u64,
    /// Fixture label.
    pub label: &'a str,
    /// Fixture kind.
    pub kind: FixtureKind,
    /// Deterministic seed.
    pub seed: u64,
    /// Default fake device for this fixture.
    pub device: Option<FakeDeviceDescriptor<'a>>,
    /// Data class.
    pub data_class: DataClass,
    /// Redaction state.
    pub redaction: RedactionState,
    /// Trace context.
    pub trace: TraceContext,
}

impl<'a> SimFixture<'a> {
    /// Creates a fixture.
    pub const fn new(id: u64, label: &'a str, kind: FixtureKind, seed: u64) -> Self {
        Self {
            id,
            label,
            kind,
            seed,
            device: None,
            data_class: DataClass::Operational,
            redaction: RedactionState::Operational,
            trace: TraceContext::EMPTY,
        }
    }

    /// Attaches a fake device.
    pub const fn with_device(mut self, device: FakeDeviceDescriptor<'a>) -> Self {
        self.device = Some(device);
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

    /// Sets trace context.
    pub const fn with_trace(mut self, trace: TraceContext) -> Self {
        self.trace = trace;
        self
    }

    /// Creates the built-in MVK smoke fixture.
    pub const fn mvk_smoke(seed: u64) -> Self {
        Self::new(1, "mvk_smoke", FixtureKind::MvkSmoke, seed).with_device(
            FakeDeviceDescriptor::new(1, "mock-accelerator", DeviceClass::Accelerator),
        )
    }

    /// Validates fixture metadata.
    pub fn validate(self) -> SimResult<()> {
        if self.id == INVALID_SIM_ID || self.seed == 0 {
            return Err(SimError::InvalidFixture);
        }
        validate_sim_label(self.label, MAX_FIXTURE_LABEL_LEN)?;
        if let Some(device) = self.device {
            device.validate()?;
        }
        self.trace.validate()?;
        validate_redaction(self.data_class, self.redaction)
    }
}

/// Simulation scenario with fixed-capacity steps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SimScenario<'a, const N: usize> {
    /// Stable scenario id.
    pub id: u64,
    /// Scenario label.
    pub label: &'a str,
    /// Fixture backing this scenario.
    pub fixture: SimFixture<'a>,
    /// Initial deterministic clock.
    pub clock: SimClock,
    /// Scenario status.
    pub status: ScenarioStatus,
    steps: [Option<FixtureStep<'a>>; N],
    len: usize,
}

impl<'a, const N: usize> SimScenario<'a, N> {
    /// Creates an empty scenario.
    pub const fn new(id: u64, label: &'a str, fixture: SimFixture<'a>, clock: SimClock) -> Self {
        Self {
            id,
            label,
            fixture,
            clock,
            status: ScenarioStatus::Planned,
            steps: [None; N],
            len: 0,
        }
    }

    /// Sets scenario status.
    pub const fn with_status(mut self, status: ScenarioStatus) -> Self {
        self.status = status;
        self
    }

    /// Returns step count.
    pub const fn len(self) -> usize {
        self.len
    }

    /// Returns `true` when no steps are present.
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }

    /// Adds a step.
    pub fn add_step(&mut self, step: FixtureStep<'a>) -> SimResult<()> {
        if self.len >= N || self.len >= MAX_FIXTURE_STEPS {
            return Err(SimError::CapacityExceeded);
        }
        step.validate()?;
        if self.find_step(step.id).is_some() {
            return Err(SimError::Duplicate);
        }
        self.steps[self.len] = Some(step);
        self.len += 1;
        Ok(())
    }

    /// Finds a step by id.
    pub fn find_step(self, id: u64) -> Option<FixtureStep<'a>> {
        let mut index = 0;
        while index < self.len {
            if let Some(step) = self.steps[index] {
                if step.id == id {
                    return Some(step);
                }
            }
            index += 1;
        }
        None
    }

    /// Returns a step by index.
    pub fn step(self, index: usize) -> Option<FixtureStep<'a>> {
        if index >= self.len {
            None
        } else {
            self.steps[index]
        }
    }

    /// Validates scenario metadata.
    pub fn validate(self) -> SimResult<()> {
        if self.id == INVALID_SIM_ID {
            return Err(SimError::InvalidFixture);
        }
        validate_sim_label(self.label, MAX_FIXTURE_LABEL_LEN)?;
        self.fixture.validate()?;
        self.clock.validate()?;
        if self.len > N || self.len > MAX_FIXTURE_STEPS {
            return Err(SimError::InvalidFixture);
        }
        let mut index = 0;
        while index < self.len {
            let Some(step) = self.steps[index] else {
                return Err(SimError::Internal);
            };
            step.validate()?;
            index += 1;
        }
        Ok(())
    }
}

/// Fixed-capacity fixture set.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SimFixtureSet<'a, const N: usize> {
    fixtures: [Option<SimFixture<'a>>; N],
    len: usize,
}

impl<'a, const N: usize> SimFixtureSet<'a, N> {
    /// Creates an empty fixture set.
    pub const fn new() -> Self {
        Self {
            fixtures: [None; N],
            len: 0,
        }
    }

    /// Returns fixture count.
    pub const fn len(self) -> usize {
        self.len
    }

    /// Returns `true` when empty.
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }

    /// Adds a fixture.
    pub fn add(&mut self, fixture: SimFixture<'a>) -> SimResult<()> {
        if self.len >= N {
            return Err(SimError::CapacityExceeded);
        }
        fixture.validate()?;
        if self.find(fixture.id).is_some() {
            return Err(SimError::Duplicate);
        }
        self.fixtures[self.len] = Some(fixture);
        self.len += 1;
        Ok(())
    }

    /// Finds a fixture by id.
    pub fn find(self, id: u64) -> Option<SimFixture<'a>> {
        let mut index = 0;
        while index < self.len {
            if let Some(fixture) = self.fixtures[index] {
                if fixture.id == id {
                    return Some(fixture);
                }
            }
            index += 1;
        }
        None
    }
}

impl<'a, const N: usize> Default for SimFixtureSet<'a, N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Module boundary descriptor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FixturesDescriptor<'a> {
    /// Human-readable descriptor name.
    pub name: &'a str,
    /// Descriptor version.
    pub version: u32,
}

impl<'a> FixturesDescriptor<'a> {
    /// Creates a fixtures descriptor.
    pub const fn new(name: &'a str, version: u32) -> Self {
        Self { name, version }
    }
}
