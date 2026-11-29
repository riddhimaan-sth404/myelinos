# MyelinOS

**Canonical Architecture & Implementation Baseline (`v0.1.0-alpha.0`)**

> *Myelin is a Linux-native autonomous computing platform. Its operating-system substrate provides authoritative identity enforcement, isolation, resource control, system state, artifact management, transactions, audit, and recovery. Its agent runtime provides intelligence, planning, memory, delegation, experimentation, and goal-directed execution. The runtime uses the substrate through explicit, authenticated, authorized interfaces; it does not replace the substrate's authority.*

---

## Architecture Overview

Myelin separates deterministic platform enforcement from probabilistic model proposals across strict trust and privilege boundaries:

| Privilege Tier | Process / Component | Authority & Key Material | Accepted Callers |
| :--- | :--- | :--- | :--- |
| **T0** | `myelind`, runtime, CLI, desktop | No host-privileged capability, no signing keys | Authenticated local clients (`SO_PEERCRED` + `pidfd`) |
| **T1** | `myelin-policy` | Signs attenuable capability tokens & policy bundles | T0 over authenticated IPC |
| **T2** | `myelin-privileged-helpers` | Narrow typed Linux ops (namespaces, cgroups, mounts) | **T1 only** via signed policy bundles |

### Core Design Invariants
- **One authority per concept (`INV-01`):** No parallel Domain, identity, generation, or recovery authority.
- **Orchestration is not authority (`INV-02`):** `myelind` coordinates; T1/T2 authorize and enforce.
- **No ambient authority (`INV-05`–`INV-06`):** Capabilities use signed, attenuation-only tokens with short lifetimes and monotonic revocation epochs.
- **Capability honesty (`INV-11`, `INV-22`):** Missing Linux kernel controls are reported as `Unsupported` or `Degraded`—never falsely claimed as `Enforced`.
- **Untrusted content & Rule of Two (`INV-08`, `INV-25`):** Ingested external content is taint-tagged; holding private data + external content + external egress requires explicit digest-bound human approval.
- **Deterministic verification precedence (`INV-20`):** Failing deterministic checks always block candidate promotion regardless of LLM judge approval.

---

## Repository Structure (Phases 0–13)

```text
myelinos/
├── Cargo.toml                  # Workspace manifest (Edition 2024)
├── Cargo.lock                  # Pinned dependency lockfile
├── rust-toolchain.toml         # Pinned Rust 1.98.1 toolchain
├── docs/                       # Phase 0 Architecture Freeze & Phase 13 ADRs
│   ├── decisions.md            # §59 architecture freeze decisions
│   ├── invariants-oracle-map.md# INV-01..INV-25 test oracle mapping
│   ├── threat-model.md         # Adversary mitigations & IPC contract
│   └── adr/0001-kernel-work-governance.md
├── crates/
│   ├── foundational/           # myelin-types, myelin-core, myelin-identity
│   ├── platform/               # myelin-audit, myelin-policy, myelin-backend, myelin-domain,
│   │                           # myelin-resource, myelin-store, myelin-api, myelin-workspace,
│   │                           # myelin-artifact, myelin-package, myelin-state,
│   │                           # myelin-generation, myelin-transaction, myelin-recovery
│   ├── runtime-core/           # Phase 6: myelin-architecture, myelin-compiler,
│   │                           # myelin-capabilities, myelin-spawn, myelin-kernel
│   ├── intelligence/           # Phase 7: myelin-llm, myelin-context, myelin-memory,
│   │                           # myelin-semantic, myelin-web, myelin-tools,
│   │                           # myelin-transport, myelin-harness
│   └── verification-evolution/ # Phases 8–9: myelin-org, myelin-evidence, myelin-critique,
│                               # myelin-reputation, myelin-verification, myelin-evaluation,
│                               # myelin-counterfactual, myelin-experiment, myelin-evolution
├── system/
│   ├── myelind/                # T0 orchestrator daemon
│   ├── privileged-helpers/     # T2 narrow typed-operation helper
│   ├── linux-backend/          # Linux namespaces, cgroups v2, seccomp, Landlock, pidfd
│   └── service-units/          # systemd service unit definitions
├── cli/myelin-cli/             # `myelin` diagnostics & platform CLI
├── desktop/myelin-desktop/     # Phase 10: digest-bound approvals & accessibility state
├── build/myelin-release/       # Phases 11–12: TUF update verification & boot integrity
└── tests/invariants/           # INV-01..INV-25 and Phases 1–13 integration tests
```

---

## Reproducible Build & Verification

### Linux / WSL2 (Recommended)

```bash
# Run all workspace unit, property-based, and Phase 1–13 invariant tests (locked)
cargo test --workspace --locked

# Probe actual Linux kernel isolation capabilities on the host
cargo run -q -p myelin-cli -- probe

# Inspect platform status as JSON
cargo run -q -p myelin-cli -- status --json

# Assemble and verify the MyelinOS base rootfs + SHA-256 SBOM (Linux / WSL2)
./build/images/build-rootfs.sh /tmp/myelinos-rootfs
```

### LFS Base Bootstrap & Installer
- **LFS Manifest & Bootstrap:** [build/bootstrap/lfs-manifest.toml](build/bootstrap/lfs-manifest.toml) and [build/bootstrap/build-lfs-base.sh](build/bootstrap/build-lfs-base.sh)
- **Package Closure:** [build/packages/base-packages.json](build/packages/base-packages.json)
- **Rootfs Assembler:** [build/images/build-rootfs.sh](build/images/build-rootfs.sh)
- **Disk Installer:** [build/installer/myelin-install.sh](build/installer/myelin-install.sh)

> **Note:** On non-Linux hosts (such as Windows), `myelin-linux-backend` probes honestly and reports Linux kernel isolation controls as `Unsupported` per `INV-11` and `INV-22`. Run inside Linux or WSL2 to exercise `SO_PEERCRED` + `pidfd_open(2)` live peer identity and Linux capability probing.

---

## Documentation Index

- [Phase 0 Decisions (§59)](docs/decisions.md)
- [System-Wide Invariants & Test Oracle Map (INV-01..INV-25)](docs/invariants-oracle-map.md)
- [Threat Model & Authenticated IPC Contract](docs/threat-model.md)
- [ADR-0001: Kernel Work Governance (INV-24)](docs/adr/0001-kernel-work-governance.md)

---

## Grounded Technical References

- **Linux Control Groups v2 (cgroups v2):** [Linux Kernel Admin Guide — cgroup-v2](https://www.kernel.org/doc/html/latest/admin-guide/cgroup-v2.html)
- **Landlock LSM:** [Linux Kernel User-Space API — Landlock](https://docs.kernel.org/userspace-api/landlock.html)
- **Process File Descriptors (`pidfd_open`):** [Linux Programmer's Manual — `pidfd_open(2)`](https://man7.org/linux/man-pages/man2/pidfd_open.2.html)
- **SQLite Write-Ahead Logging (WAL):** [SQLite Official Documentation — Write-Ahead Logging](https://www.sqlite.org/wal.html)
- **The Update Framework (TUF):** [The Update Framework Specification](https://theupdateframework.io/specification/)

---

## License

Licensed under the **Apache License, Version 2.0**.
