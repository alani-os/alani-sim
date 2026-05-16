#[test]
fn repository_identity_is_stable() {
    assert_eq!(alani_sim::repository_name(), "alani-sim");
    assert_eq!(
        alani_sim::module_names(),
        ["qemu", "fake_devices", "determinism", "fixtures"]
    );

    let info = alani_sim::component_info();
    assert_eq!(info.status, alani_sim::ComponentStatus::Experimental);

    let catalog = alani_sim::sim_catalog();
    assert_eq!(catalog.repository, "alani-sim");
    assert_eq!(catalog.module_count, alani_sim::module_names().len());
    assert_ne!(catalog.features & alani_sim::SIM_FEATURE_QEMU, 0);
    assert_eq!(catalog.validate(), Ok(()));
}

#[test]
fn deterministic_clock_rng_and_replay_are_validated() {
    let clock = alani_sim::SimClock::new(10);
    assert_eq!(clock.validate(), Ok(()));
    assert_eq!(clock.advance(3).now_ns, 30);
    assert_eq!(
        alani_sim::SimClock::new(0).validate(),
        Err(alani_sim::SimError::InvalidDeterminism)
    );

    let mut left = alani_sim::DeterministicRng::new(0x5eed);
    let mut right = alani_sim::DeterministicRng::new(0x5eed);
    assert_eq!(left.next_u64(), right.next_u64());
    assert_eq!(left.next_bounded(7), right.next_bounded(7));
    assert_eq!(left.draws(), 2);
    assert_eq!(
        alani_sim::DeterministicRng::new(0).next_u64(),
        Err(alani_sim::SimError::InvalidDeterminism)
    );

    let mut log: alani_sim::ReplayLog<'_, 4> = alani_sim::ReplayLog::new(0x5eed);
    log.push(alani_sim::ReplayEvent::new(
        1,
        10,
        alani_sim::ReplayEventKind::BootStart,
        "boot",
        "start",
    ))
    .unwrap();
    log.push(
        alani_sim::ReplayEvent::new(
            2,
            10,
            alani_sim::ReplayEventKind::DeviceCall,
            "devices",
            "sys_infer",
        )
        .with_value(1)
        .with_trace(alani_sim::TraceContext::new(42, 7)),
    )
    .unwrap();

    assert_eq!(log.len(), 2);
    assert!(log
        .first_kind(alani_sim::ReplayEventKind::DeviceCall)
        .unwrap()
        .requires_audit());
    assert_eq!(log.validate(), Ok(()));

    let ordered_error = log.push(alani_sim::ReplayEvent::new(
        2,
        11,
        alani_sim::ReplayEventKind::RunComplete,
        "runtime",
        "done",
    ));
    assert_eq!(ordered_error, Err(alani_sim::SimError::InvalidReplay));
}

#[test]
fn fake_device_registry_enforces_lifecycle_operations_and_faults() {
    let mut registry: alani_sim::FakeDeviceRegistry<'_, 4> = alani_sim::FakeDeviceRegistry::new();
    let console =
        alani_sim::FakeDeviceDescriptor::new(1, "console0", alani_sim::DeviceClass::Console);
    registry.register(console).unwrap();
    assert_eq!(
        registry.register(console),
        Err(alani_sim::SimError::Duplicate)
    );

    let opened = registry
        .call(alani_sim::DeviceCall::new(
            1,
            alani_sim::DeviceOperation::Open,
            "open_console",
        ))
        .unwrap();
    assert!(opened.is_ok());
    assert_eq!(opened.bytes, 0);

    let write_before_open = registry.call(
        alani_sim::DeviceCall::new(1, alani_sim::DeviceOperation::Write, "write_console")
            .with_lengths(12, 0),
    );
    assert_eq!(
        write_before_open,
        Err(alani_sim::SimError::DeviceUnavailable)
    );

    let mut open_registry: alani_sim::FakeDeviceRegistry<'_, 4> =
        alani_sim::FakeDeviceRegistry::new();
    open_registry
        .register(console.with_state(alani_sim::DeviceState::Open))
        .unwrap();
    let wrote = open_registry
        .call(
            alani_sim::DeviceCall::new(1, alani_sim::DeviceOperation::Write, "write_console")
                .with_lengths(12, 0),
        )
        .unwrap();
    assert_eq!(wrote.status, alani_sim::FakeDeviceStatus::Ok);
    assert_eq!(wrote.bytes, 12);

    let unsupported = open_registry
        .call(alani_sim::DeviceCall::new(
            1,
            alani_sim::DeviceOperation::Read,
            "read_console",
        ))
        .unwrap();
    assert_eq!(unsupported.status, alani_sim::FakeDeviceStatus::Unsupported);

    let oversized = alani_sim::DeviceCall::new(1, alani_sim::DeviceOperation::Write, "too_large")
        .with_lengths(65 * 1024, 0)
        .validate();
    assert_eq!(oversized, Err(alani_sim::SimError::BufferTooLarge));

    let mut faulted_registry: alani_sim::FakeDeviceRegistry<'_, 2> =
        alani_sim::FakeDeviceRegistry::new();
    faulted_registry
        .register(
            alani_sim::FakeDeviceDescriptor::new(2, "audit0", alani_sim::DeviceClass::AuditStorage)
                .with_fault(alani_sim::DeviceFault::new(9, "disk_fault", true)),
        )
        .unwrap();
    let fault = faulted_registry
        .call(alani_sim::DeviceCall::new(
            2,
            alani_sim::DeviceOperation::Append,
            "append_evidence",
        ))
        .unwrap();
    assert_eq!(fault.status, alani_sim::FakeDeviceStatus::Fault);
    assert!(fault.audit_required);
}

#[test]
fn fixtures_model_mvk_boot_expectations() {
    let fixture = alani_sim::SimFixture::mvk_smoke(0x5eed);
    assert_eq!(fixture.validate(), Ok(()));

    let mut scenario: alani_sim::SimScenario<'_, 8> =
        alani_sim::SimScenario::new(1, "mvk_boot", fixture, alani_sim::SimClock::new(1));
    scenario
        .add_step(
            alani_sim::FixtureStep::new(1, "firmware", alani_sim::FixtureKind::Boot)
                .with_milestone(alani_sim::BootMilestone::FirmwareEntry),
        )
        .unwrap();
    scenario
        .add_step(
            alani_sim::FixtureStep::new(2, "runtime", alani_sim::FixtureKind::Runtime)
                .with_milestone(alani_sim::BootMilestone::RuntimeStarted)
                .with_timeout(50),
        )
        .unwrap();
    scenario
        .add_step(
            alani_sim::FixtureStep::new(3, "audit", alani_sim::FixtureKind::Audit)
                .with_milestone(alani_sim::BootMilestone::AuditVerified)
                .with_expectation(alani_sim::FixtureExpectation::new(
                    alani_sim::ReplayEventKind::Evidence,
                    "audit_verified",
                )),
        )
        .unwrap();

    assert_eq!(scenario.len(), 3);
    assert_eq!(
        scenario.find_step(2).unwrap().milestone,
        Some(alani_sim::BootMilestone::RuntimeStarted)
    );
    assert_eq!(scenario.validate(), Ok(()));
    assert_eq!(
        scenario.add_step(alani_sim::FixtureStep::new(
            3,
            "duplicate",
            alani_sim::FixtureKind::Boot
        )),
        Err(alani_sim::SimError::Duplicate)
    );

    let secret_without_redaction =
        alani_sim::SimFixture::new(2, "secret", alani_sim::FixtureKind::Audit, 1).with_redaction(
            alani_sim::DataClass::Secret,
            alani_sim::RedactionState::UnredactedSensitive,
        );
    assert_eq!(
        secret_without_redaction.validate(),
        Err(alani_sim::SimError::InvalidRedaction)
    );
}

#[test]
fn qemu_run_plan_validates_boot_image_console_and_extra_args() {
    let machine = alani_sim::QemuMachine::new(1, "x86-smoke", alani_sim::QemuTarget::X86_64)
        .with_machine("q35")
        .with_cpu("qemu64")
        .with_resources(1024, 2);
    let boot =
        alani_sim::BootImage::new("target/alani-kernel", alani_sim::FirmwareKind::DirectKernel)
            .with_initrd("target/initrd.img")
            .with_manifest("target/boot.json")
            .with_kernel_args("console=ttyS0 audit=on");
    let mut plan: alani_sim::QemuRunPlan<'_, 2> =
        alani_sim::QemuRunPlan::new(1, "mvk-qemu-smoke", machine, boot)
            .with_console(alani_sim::ConsoleCapture::new(
                alani_sim::QemuSerial::Stdio,
                "alani init ready",
            ))
            .with_trace(alani_sim::TraceContext::new(7, 9));
    plan.add_arg("-snapshot").unwrap();
    plan.add_arg("-no-reboot").unwrap();

    assert_eq!(plan.executable(), "qemu-system-x86_64");
    assert_eq!(plan.arg_count(), 2);
    assert_eq!(plan.arg(1), Some("-no-reboot"));
    assert_eq!(plan.validate(), Ok(()));
    assert_eq!(
        plan.add_arg("-serial"),
        Err(alani_sim::SimError::CapacityExceeded)
    );

    let missing_uefi = alani_sim::BootImage::new("kernel", alani_sim::FirmwareKind::Uefi);
    assert_eq!(
        missing_uefi.validate(),
        Err(alani_sim::SimError::InvalidQemuPlan)
    );

    let invalid_console = alani_sim::ConsoleCapture::new(alani_sim::QemuSerial::Stdio, "")
        .with_redaction(
            alani_sim::DataClass::Sensitive,
            alani_sim::RedactionState::Operational,
        );
    assert_eq!(
        invalid_console.validate(),
        Err(alani_sim::SimError::MissingField)
    );
}
