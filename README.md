# alani-sim

Host-side simulator, QEMU harness, fake devices, deterministic test world, and simulated boot flow.

| Field | Value |
|---|---|
| Tier | MVK required |
| Owner | Simulation team |
| Aliases | `alani-emulator` |
| Architectural dependencies | `alani-platform`, `alani-devices`, `alani-storage`, `alani-network`, `alani-observability`, `alani-boot` |

## Quick start

```bash
cargo fmt -- --check
cargo test --all-features
cargo test --no-default-features --lib
cargo clippy --all-features -- -D warnings
```

This crate is a dependency-free Rust skeleton for the simulator contracts in `alani-spec`.
It exposes stable validation types for:

- deterministic clocks, pseudo-random seeds, and replay logs
- fake-device descriptors, lifecycle checks, operation bitsets, and call results
- MVK fixtures, boot milestones, scenarios, and audit expectations
- QEMU machine profiles, boot images, console capture, and run plans

Keep public API changes synchronized with `docs/repositories/alani-sim.md`, Doc 13, Doc 19, Doc 42, Doc 43, and Doc 45.
