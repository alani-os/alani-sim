//! Deterministic clocks, pseudo-randomness, and replay records.
//!
//! Simulation must be reproducible from a seed and replay log. This module
//! models the deterministic metadata without depending on real platform timers
//! or host entropy.

use crate::{validate_sim_label, SimError, SimResult, TraceContext, MAX_SIM_LABEL_LEN};

/// Stable simulation step identifier.
pub type SimStepId = u64;

/// Deterministic instant measured in simulated nanoseconds.
pub type SimInstant = u64;

/// Maximum replay events in the host-mode replay log.
pub const MAX_REPLAY_EVENTS: usize = 128;

/// Deterministic simulation clock.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SimClock {
    /// Current simulated time in nanoseconds.
    pub now_ns: SimInstant,
    /// Fixed tick duration.
    pub tick_ns: u64,
    /// Current step number.
    pub step: SimStepId,
}

impl SimClock {
    /// Creates a deterministic simulation clock.
    pub const fn new(tick_ns: u64) -> Self {
        Self {
            now_ns: 0,
            tick_ns,
            step: 0,
        }
    }

    /// Validates clock metadata.
    pub const fn validate(self) -> SimResult<()> {
        if self.tick_ns == 0 {
            Err(SimError::InvalidDeterminism)
        } else {
            Ok(())
        }
    }

    /// Advances by one tick.
    pub const fn tick(mut self) -> Self {
        self.now_ns = self.now_ns.saturating_add(self.tick_ns);
        self.step = self.step.saturating_add(1);
        self
    }

    /// Advances by `count` ticks.
    pub const fn advance(mut self, count: u64) -> Self {
        let mut remaining = count;
        while remaining > 0 {
            self = self.tick();
            remaining -= 1;
        }
        self
    }
}

/// Small deterministic pseudo-random generator for host-mode fixtures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeterministicRng {
    /// Initial seed.
    pub seed: u64,
    state: u64,
    draws: u64,
}

impl DeterministicRng {
    /// Creates a deterministic RNG from a nonzero seed.
    pub const fn new(seed: u64) -> Self {
        Self {
            seed,
            state: seed,
            draws: 0,
        }
    }

    /// Validates RNG metadata.
    pub const fn validate(self) -> SimResult<()> {
        if self.seed == 0 {
            Err(SimError::InvalidDeterminism)
        } else {
            Ok(())
        }
    }

    /// Returns number of draws.
    pub const fn draws(self) -> u64 {
        self.draws
    }

    /// Returns next deterministic u64.
    pub fn next_u64(&mut self) -> SimResult<u64> {
        self.validate()?;
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        if x == 0 {
            x = self.seed ^ 0x9e37_79b9_7f4a_7c15;
        }
        self.state = x;
        self.draws = self.draws.saturating_add(1);
        Ok(x)
    }

    /// Returns next deterministic value in `0..upper`.
    pub fn next_bounded(&mut self, upper: u64) -> SimResult<u64> {
        if upper == 0 {
            return Err(SimError::InvalidDeterminism);
        }
        Ok(self.next_u64()? % upper)
    }
}

/// Replay event kind.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReplayEventKind {
    /// Simulation boot started.
    BootStart = 1,
    /// Boot reached a milestone.
    BootMilestone = 2,
    /// Device was registered.
    DeviceRegistered = 3,
    /// Device operation was invoked.
    DeviceCall = 4,
    /// Interrupt was injected.
    Interrupt = 5,
    /// Timer tick occurred.
    TimerTick = 6,
    /// Network packet or loopback frame was injected.
    NetworkPacket = 7,
    /// Storage block operation was simulated.
    StorageIo = 8,
    /// Audit or trace evidence was emitted.
    Evidence = 9,
    /// Run completed.
    RunComplete = 10,
    /// Fault was injected or observed.
    Fault = 11,
}

impl ReplayEventKind {
    /// Stable event-kind label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::BootStart => "boot_start",
            Self::BootMilestone => "boot_milestone",
            Self::DeviceRegistered => "device_registered",
            Self::DeviceCall => "device_call",
            Self::Interrupt => "interrupt",
            Self::TimerTick => "timer_tick",
            Self::NetworkPacket => "network_packet",
            Self::StorageIo => "storage_io",
            Self::Evidence => "evidence",
            Self::RunComplete => "run_complete",
            Self::Fault => "fault",
        }
    }

    /// Returns `true` when event is audit-relevant.
    pub const fn requires_audit(self) -> bool {
        matches!(
            self,
            Self::DeviceCall | Self::Interrupt | Self::StorageIo | Self::Evidence | Self::Fault
        )
    }
}

/// Replay event for deterministic simulation evidence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReplayEvent<'a> {
    /// Monotonic step.
    pub step: SimStepId,
    /// Simulated timestamp.
    pub timestamp_ns: SimInstant,
    /// Event kind.
    pub kind: ReplayEventKind,
    /// Component label.
    pub component: &'a str,
    /// Event label.
    pub label: &'a str,
    /// Deterministic value, opcode, or status code.
    pub value: u64,
    /// Trace context.
    pub trace: TraceContext,
}

impl<'a> ReplayEvent<'a> {
    /// Creates a replay event.
    pub const fn new(
        step: SimStepId,
        timestamp_ns: SimInstant,
        kind: ReplayEventKind,
        component: &'a str,
        label: &'a str,
    ) -> Self {
        Self {
            step,
            timestamp_ns,
            kind,
            component,
            label,
            value: 0,
            trace: TraceContext::EMPTY,
        }
    }

    /// Sets deterministic value.
    pub const fn with_value(mut self, value: u64) -> Self {
        self.value = value;
        self
    }

    /// Sets trace context.
    pub const fn with_trace(mut self, trace: TraceContext) -> Self {
        self.trace = trace;
        self
    }

    /// Returns `true` when event should be emitted as audit evidence.
    pub const fn requires_audit(self) -> bool {
        self.kind.requires_audit()
    }

    /// Validates event metadata.
    pub fn validate(self) -> SimResult<()> {
        validate_sim_label(self.component, MAX_SIM_LABEL_LEN)?;
        validate_sim_label(self.label, MAX_SIM_LABEL_LEN)?;
        self.trace.validate()
    }
}

/// Fixed-capacity replay log.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReplayLog<'a, const N: usize> {
    /// Deterministic seed that produced the log.
    pub seed: u64,
    events: [Option<ReplayEvent<'a>>; N],
    len: usize,
}

impl<'a, const N: usize> ReplayLog<'a, N> {
    /// Creates an empty replay log.
    pub const fn new(seed: u64) -> Self {
        Self {
            seed,
            events: [None; N],
            len: 0,
        }
    }

    /// Returns event count.
    pub const fn len(self) -> usize {
        self.len
    }

    /// Returns `true` when no events are present.
    pub const fn is_empty(self) -> bool {
        self.len == 0
    }

    /// Adds a replay event, requiring monotonic step/timestamp order.
    pub fn push(&mut self, event: ReplayEvent<'a>) -> SimResult<()> {
        if self.seed == 0 {
            return Err(SimError::InvalidDeterminism);
        }
        if self.len >= N || self.len >= MAX_REPLAY_EVENTS {
            return Err(SimError::CapacityExceeded);
        }
        event.validate()?;
        if self.len > 0 {
            let Some(previous) = self.events[self.len - 1] else {
                return Err(SimError::Internal);
            };
            if event.step <= previous.step || event.timestamp_ns < previous.timestamp_ns {
                return Err(SimError::InvalidReplay);
            }
        }
        self.events[self.len] = Some(event);
        self.len += 1;
        Ok(())
    }

    /// Returns event by index.
    pub fn event(self, index: usize) -> Option<ReplayEvent<'a>> {
        if index >= self.len {
            None
        } else {
            self.events[index]
        }
    }

    /// Finds first event by kind.
    pub fn first_kind(self, kind: ReplayEventKind) -> Option<ReplayEvent<'a>> {
        let mut index = 0;
        while index < self.len {
            if let Some(event) = self.events[index] {
                if event.kind as u8 == kind as u8 {
                    return Some(event);
                }
            }
            index += 1;
        }
        None
    }

    /// Validates replay log metadata.
    pub fn validate(self) -> SimResult<()> {
        if self.seed == 0 {
            return Err(SimError::InvalidDeterminism);
        }
        if self.len > N || self.len > MAX_REPLAY_EVENTS {
            return Err(SimError::InvalidReplay);
        }
        let mut index = 0;
        while index < self.len {
            let Some(event) = self.events[index] else {
                return Err(SimError::Internal);
            };
            event.validate()?;
            if index > 0 {
                let Some(previous) = self.events[index - 1] else {
                    return Err(SimError::Internal);
                };
                if event.step <= previous.step || event.timestamp_ns < previous.timestamp_ns {
                    return Err(SimError::InvalidReplay);
                }
            }
            index += 1;
        }
        Ok(())
    }
}

impl<'a, const N: usize> Default for ReplayLog<'a, N> {
    fn default() -> Self {
        Self::new(1)
    }
}

/// Module boundary descriptor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeterminismDescriptor<'a> {
    /// Human-readable descriptor name.
    pub name: &'a str,
    /// Descriptor version.
    pub version: u32,
}

impl<'a> DeterminismDescriptor<'a> {
    /// Creates a determinism descriptor.
    pub const fn new(name: &'a str, version: u32) -> Self {
        Self { name, version }
    }
}
