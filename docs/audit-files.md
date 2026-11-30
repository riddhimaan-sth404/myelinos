# Baseline file inventory

Tree `d6879ca436e8a138daef1a8baeb6d59a0e13eddd` contains 116 tracked files. The line counts identify the reviewed revision, including files subsequently replaced or removed. The [architecture assessment](audit.md) gives the consequences and acceptance criteria. Generated build products and Git internals are outside this source inventory.

| Repository-relative path | Baseline lines | File-level assessment |
| --- | ---: | --- |
| `.gitignore` | 20 | Excludes Cargo outputs, SQLite data and local files. Generated outputs were excluded from the baseline audit. |
| `Cargo.lock` | 1784 | Pins the Rust dependency graph and registry checksums. This lock covers no kernel, LFS userland or release image. |
| `Cargo.toml` | 152 | Workspace membership, shared dependencies, edition, license and MSRV. The breadth of member crates does not imply boot-time service wiring. |
| `README.md` | 117 | Advertised strict T0/T1/T2 process boundaries, LFS assembly and a disk installer. Entrypoints and unit definitions did not provide these guarantees. |
| `build/bootstrap/build-lfs-base.sh` | 40 | Created directories and printed the toolchain stage. It invoked an assembler that removed the target directory. |
| `build/bootstrap/lfs-manifest.toml` | 41 | Listed desired kernel features and versions. No baseline build step resolved these into checked source archives or compiler invocations. |
| `build/images/build-rootfs.sh` | 66 | Removed the destination, overwrote account databases, copied host-built binaries, and tested them on the host. The checksum output fell inside its own input tree. |
| `build/installer/myelin-install.sh` | 30 | Preflight printed intended subvolumes and a format confirmation hint. No branch implemented installation, generation switching or bootloader setup. |
| `build/myelin-release/Cargo.toml` | 12 | Package `myelin-release` declares `chrono`, `myelin-core`, `myelin-types`, `serde`. |
| `build/myelin-release/src/lib.rs` | 159 | Checks declared expiry and cross-role version numbers. Root signature count and boot-integrity inputs are caller-supplied. No cryptographic TUF client, boot measurement or update installation. |
| `build/packages/base-packages.json` | 14 | Handwritten seven-entry version list included linux-headers. It lacked the complete closure, sources, hashes and evidence of installed files. |
| `cli/myelin-cli/Cargo.toml` | 20 | Package `myelin-cli` declares `clap`, `myelin-audit`, `myelin-backend`, `myelin-linux-backend`, `myelin-policy`, `myelin-store`, `myelin-types`, `serde_json`. Binary target `myelin`. |
| `cli/myelin-cli/src/main.rs` | 94 | Local probe, compiled-in version/status and direct SQLite audit inspection. No daemon client or CLI path for creating and supervising an authorized Domain. |
| `crates/foundational/myelin-core/Cargo.toml` | 13 | Package `myelin-core` declares `hex`, `myelin-types`, `serde`, `serde_json`, `sha2`. |
| `crates/foundational/myelin-core/src/lib.rs` | 60 | SHA-256 of bytes and generation comparison are implemented. Generic JSON hashing does not define canonical ordering for arbitrary map inputs. |
| `crates/foundational/myelin-identity/Cargo.toml` | 11 | Package `myelin-identity` declares `chrono`, `myelin-types`, `serde`. |
| `crates/foundational/myelin-identity/src/lib.rs` | 117 | Models principals and validates UID/liveness fields. Peer credentials are serializable and liveness is represented by booleans. Binding them to a connected socket depends on the server. |
| `crates/foundational/myelin-types/Cargo.toml` | 12 | Package `myelin-types` declares `chrono`, `serde`, `thiserror`, `uuid`. |
| `crates/foundational/myelin-types/src/lib.rs` | 312 | Distinct ID newtypes, API version, error classes and trust-class composition provide a usable shared vocabulary. A typed ID alone authenticates no process. |
| `crates/intelligence/myelin-context/Cargo.toml` | 10 | Package `myelin-context` declares `myelin-types`, `serde`. |
| `crates/intelligence/myelin-context/src/lib.rs` | 60 | Builds a budgeted context and combines item trust classes. Trust and token estimates come from supplied items. No quarantined reader or provider disclosure boundary is installed. |
| `crates/intelligence/myelin-harness/Cargo.toml` | 11 | Package `myelin-harness` declares `myelin-llm`, `myelin-types`, `serde`. |
| `crates/intelligence/myelin-harness/src/lib.rs` | 39 | Recorded provider and replay-mode rules enable deterministic fixtures. Real side-effect recording and playback from a durable flight record are absent. |
| `crates/intelligence/myelin-llm/Cargo.toml` | 11 | Package `myelin-llm` declares `chrono`, `myelin-types`, `serde`. |
| `crates/intelligence/myelin-llm/src/lib.rs` | 108 | Provider trait, recorded responses and token accounting. Admission checks only usage before the request and can overshoot the budget. No production provider integration. |
| `crates/intelligence/myelin-memory/Cargo.toml` | 12 | Package `myelin-memory` declares `chrono`, `myelin-types`, `serde`, `uuid`. |
| `crates/intelligence/myelin-memory/src/lib.rs` | 97 | In-memory items support provenance, contradiction links and time-of-belief queries. Persistence, cross-Domain access control and restart behavior are missing. |
| `crates/intelligence/myelin-semantic/Cargo.toml` | 10 | Package `myelin-semantic` declares `myelin-types`, `serde`. |
| `crates/intelligence/myelin-semantic/src/lib.rs` | 46 | Rebuilds a deterministic text-based symbol index from provided sources. A full language parser and incremental persistent project indexing are missing. |
| `crates/intelligence/myelin-tools/Cargo.toml` | 14 | Package `myelin-tools` declares `myelin-core`, `myelin-identity`, `myelin-policy`, `myelin-types`, `serde`, `serde_json`. |
| `crates/intelligence/myelin-tools/src/lib.rs` | 117 | Checks catalog metadata, capability and repeated calls. The untrusted proposal contains the approval flag. No command executor or privileged dispatch boundary. |
| `crates/intelligence/myelin-transport/Cargo.toml` | 13 | Package `myelin-transport` declares `chrono`, `myelin-types`, `serde`, `serde_json`, `uuid`. |
| `crates/intelligence/myelin-transport/src/lib.rs` | 34 | Defines a serializable inter-agent message. Delivery, authentication, ordering, expiry enforcement and retransmission need a transport implementation. |
| `crates/intelligence/myelin-web/Cargo.toml` | 11 | Package `myelin-web` declares `myelin-backend`, `myelin-types`, `serde`. |
| `crates/intelligence/myelin-web/src/lib.rs` | 37 | Checks supplied host, port and method and labels supplied content external. It supplies zero as payload size. No resolver, connection or traffic interception. |
| `crates/platform/myelin-api/Cargo.toml` | 17 | Package `myelin-api` declares `chrono`, `libc`, `myelin-backend`, `myelin-domain`, `myelin-identity`, `myelin-policy`, `myelin-resource`, `myelin-types`, `serde`. |
| `crates/platform/myelin-api/src/ipc_linux.rs` | 55 | Uses real SO_PEERCRED and pidfd_open. The pidfd is closed immediately and boolean liveness is returned. A persistent socket service never consumes this in the baseline. |
| `crates/platform/myelin-api/src/lib.rs` | 183 | Typed request, deadline and version checks. The envelope includes peer and approval fields. A listening server must supply authenticated transport context separately. |
| `crates/platform/myelin-artifact/Cargo.toml` | 14 | Package `myelin-artifact` declares `chrono`, `ed25519-dalek`, `hex`, `myelin-core`, `myelin-types`, `serde`. |
| `crates/platform/myelin-artifact/src/lib.rs` | 155 | Hashes bytes and verifies blob signatures under a supplied key. Blobs and metadata live in process memory. Signatures bind the blob digest and leave provenance metadata outside that signature. |
| `crates/platform/myelin-audit/Cargo.toml` | 14 | Package `myelin-audit` declares `chrono`, `ed25519-dalek`, `myelin-core`, `myelin-types`, `serde`, `serde_json`. |
| `crates/platform/myelin-audit/src/lib.rs` | 331 | Builds and validates a hash chain and supports signing/checking an anchor. Off-host publication and checkpoint retrieval need operational components. |
| `crates/platform/myelin-backend/Cargo.toml` | 12 | Package `myelin-backend` declares `chrono`, `myelin-resource`, `myelin-types`, `serde`. |
| `crates/platform/myelin-backend/src/egress.rs` | 128 | In-memory host/method allow-list and request counter. The per-minute counter has no time window. No network namespace, forwarding proxy or payload policy enforcement. |
| `crates/platform/myelin-backend/src/lib.rs` | 373 | Backend interface, tier evaluator and controllable fake backend. Its full-enforcement fixture enables deterministic tests and supplies no Linux enforcement evidence. |
| `crates/platform/myelin-domain/Cargo.toml` | 13 | Package `myelin-domain` declares `chrono`, `myelin-backend`, `myelin-core`, `myelin-types`, `serde`. |
| `crates/platform/myelin-domain/src/lib.rs` | 320 | Tracks desired/actual lifecycle and stale generations. Persistent projection updates and backend operations cross separate failure boundaries. Live restart reconciliation is unproven. |
| `crates/platform/myelin-generation/Cargo.toml` | 12 | Package `myelin-generation` declares `chrono`, `myelin-core`, `myelin-types`, `serde`. |
| `crates/platform/myelin-generation/src/lib.rs` | 100 | Candidate publication, verification flag, promotion and rollback selection use in-memory records. Changing the active record does not switch a bootable system. |
| `crates/platform/myelin-package/Cargo.toml` | 13 | Package `myelin-package` declares `myelin-artifact`, `myelin-core`, `myelin-types`, `serde`, `uuid`. |
| `crates/platform/myelin-package/src/lib.rs` | 123 | Builds environment manifests and distinguishes host and project layers. Fetch, install, authenticate and activate a package closure are absent. |
| `crates/platform/myelin-policy/Cargo.toml` | 18 | Package `myelin-policy` declares `chrono`, `ed25519-dalek`, `hex`, `myelin-core`, `myelin-identity`, `myelin-resource`, `myelin-types`, `rand`, `serde`, `serde_json`. |
| `crates/platform/myelin-policy/src/lib.rs` | 442 | Ed25519 verifies root fields and policy bundles. Caveats are outside the root signature without a verified delegation chain. Revocations and the development signing key are process-local. |
| `crates/platform/myelin-recovery/Cargo.toml` | 13 | Package `myelin-recovery` declares `chrono`, `myelin-core`, `myelin-types`, `myelin-workspace`, `serde`. |
| `crates/platform/myelin-recovery/src/lib.rs` | 195 | Captures selected workspace file bytes in memory. Restore discards caller and execution IDs and writes directly. Consistency labels and revocation epochs are supplied by the caller. |
| `crates/platform/myelin-resource/Cargo.toml` | 11 | Package `myelin-resource` declares `chrono`, `myelin-types`, `serde`. |
| `crates/platform/myelin-resource/src/lib.rs` | 149 | Validates child budget bounds and declares profiles and metrics. No kernel allocation, active sibling reservation accounting or resource watchdog. |
| `crates/platform/myelin-state/Cargo.toml` | 12 | Package `myelin-state` declares `myelin-core`, `myelin-types`, `serde`, `uuid`. |
| `crates/platform/myelin-state/src/lib.rs` | 41 | StateRef captures ownership, state class, digest and location. Enforcement and reconciliation depend on other stores. |
| `crates/platform/myelin-store/Cargo.toml` | 15 | Package `myelin-store` declares `chrono`, `myelin-audit`, `myelin-domain`, `myelin-types`, `rusqlite`, `serde`, `serde_json`. |
| `crates/platform/myelin-store/src/lib.rs` | 271 | SQLite transactions commit a Domain projection, event and outbox together. Command results are persisted separately with a globally unique idempotency key. No outbox dispatcher. |
| `crates/platform/myelin-transaction/Cargo.toml` | 11 | Package `myelin-transaction` declares `chrono`, `myelin-types`, `serde`. |
| `crates/platform/myelin-transaction/src/lib.rs` | 163 | Records steps and compensation states in memory. The manager does not durably execute, undo or recover external operations after interruption. |
| `crates/platform/myelin-workspace/Cargo.toml` | 13 | Package `myelin-workspace` declares `chrono`, `myelin-core`, `myelin-types`, `serde`, `uuid`. |
| `crates/platform/myelin-workspace/src/lib.rs` | 327 | Reads and writes real files with owner checks, path validation and size accounting. Path validation precedes the file operation. ChangeSet merge updates metadata after the write. |
| `crates/runtime-core/myelin-architecture/Cargo.toml` | 12 | Package `myelin-architecture` declares `myelin-policy`, `myelin-resource`, `myelin-types`, `serde`. |
| `crates/runtime-core/myelin-architecture/src/lib.rs` | 75 | Serializable planner, memory and execution policy structures define a declarative architecture. Persistence and environment resolution are external. |
| `crates/runtime-core/myelin-capabilities/Cargo.toml` | 13 | Package `myelin-capabilities` declares `chrono`, `myelin-policy`, `myelin-types`, `serde`, `uuid`. |
| `crates/runtime-core/myelin-capabilities/src/lib.rs` | 59 | Runtime lease and escalation-request models. Validation of current policy and grant revocation requires the platform authority. |
| `crates/runtime-core/myelin-compiler/Cargo.toml` | 15 | Package `myelin-compiler` declares `chrono`, `myelin-architecture`, `myelin-core`, `myelin-policy`, `myelin-resource`, `myelin-types`, `serde`. |
| `crates/runtime-core/myelin-compiler/src/lib.rs` | 83 | Checks registered provider, provenance requirement, turn limit and forbidden capabilities and computes a digest. Full dependency closure and backend satisfiability are unverified. |
| `crates/runtime-core/myelin-kernel/Cargo.toml` | 17 | Package `myelin-kernel` declares `chrono`, `myelin-audit`, `myelin-capabilities`, `myelin-compiler`, `myelin-core`, `myelin-types`, `serde`, `serde_json`, `uuid`. |
| `crates/runtime-core/myelin-kernel/src/lib.rs` | 186 | Agent state transitions, checkpoint and runtime cursor are modeled in memory. Resume compares supplied epochs and ignores the checkpoint body. No supervised agent execution loop. |
| `crates/runtime-core/myelin-spawn/Cargo.toml` | 14 | Package `myelin-spawn` declares `myelin-core`, `myelin-policy`, `myelin-resource`, `myelin-types`, `serde`, `uuid`. |
| `crates/runtime-core/myelin-spawn/src/lib.rs` | 151 | In-memory parent and child topology checks depth, roles and budgets. It records relationships without provisioning a child process or obtaining a platform grant. |
| `crates/verification-evolution/myelin-counterfactual/Cargo.toml` | 11 | Package `myelin-counterfactual` declares `myelin-types`, `serde`, `uuid`. |
| `crates/verification-evolution/myelin-counterfactual/src/lib.rs` | 30 | Records a snapshot ID, Domain ID and production-write flag. The constructor does not provision isolation or fork a snapshot. |
| `crates/verification-evolution/myelin-critique/Cargo.toml` | 10 | Package `myelin-critique` declares `serde`, `uuid`. |
| `crates/verification-evolution/myelin-critique/src/lib.rs` | 13 | Defines an evidence-linked critique payload. Bounded critic scheduling, independence and execution are absent. |
| `crates/verification-evolution/myelin-evaluation/Cargo.toml` | 11 | Package `myelin-evaluation` declares `myelin-types`, `serde`, `uuid`. |
| `crates/verification-evolution/myelin-evaluation/src/lib.rs` | 77 | Compares metrics and counts holdout queries in memory. Claimed candidate role and measured accuracy are supplied to the API. |
| `crates/verification-evolution/myelin-evidence/Cargo.toml` | 11 | Package `myelin-evidence` declares `myelin-types`, `serde`, `uuid`. |
| `crates/verification-evolution/myelin-evidence/src/lib.rs` | 71 | Creates typed claim and evidence records in memory. Durable provenance, authenticated producers and evidence custody are absent. |
| `crates/verification-evolution/myelin-evolution/Cargo.toml` | 12 | Package `myelin-evolution` declares `myelin-architecture`, `myelin-types`, `myelin-verification`, `serde`. |
| `crates/verification-evolution/myelin-evolution/src/lib.rs` | 54 | Limits evolvable fields and uses a promotion predicate. Independent signed evaluation evidence and deployment rollback are missing. |
| `crates/verification-evolution/myelin-experiment/Cargo.toml` | 12 | Package `myelin-experiment` declares `myelin-evaluation`, `myelin-types`, `serde`, `uuid`. |
| `crates/verification-evolution/myelin-experiment/src/lib.rs` | 16 | Serializable experiment metadata. Lifecycle execution, workload isolation and publication of measured results need an experiment controller. |
| `crates/verification-evolution/myelin-org/Cargo.toml` | 14 | Package `myelin-org` declares `chrono`, `myelin-policy`, `myelin-resource`, `myelin-types`, `serde`, `uuid`. |
| `crates/verification-evolution/myelin-org/src/lib.rs` | 112 | Issues bounded contracts and tracks members and issuer revocations in memory. It does not propagate platform revocation or supervise delegated processes. |
| `crates/verification-evolution/myelin-reputation/Cargo.toml` | 10 | Package `myelin-reputation` declares `myelin-types`, `serde`. |
| `crates/verification-evolution/myelin-reputation/src/lib.rs` | 41 | Weights verified and self-reported results behind a minimum evidence count. No event-backed or time-decayed history is calculated by the score function. |
| `crates/verification-evolution/myelin-verification/Cargo.toml` | 10 | Package `myelin-verification` declares `myelin-types`, `serde`. |
| `crates/verification-evolution/myelin-verification/src/lib.rs` | 47 | Checks declared model lineage and gives deterministic failure precedence. Trusted lineage and independent result collection are outside these predicates. |
| `desktop/myelin-desktop/Cargo.toml` | 14 | Package `myelin-desktop` declares `chrono`, `myelin-core`, `myelin-types`, `serde`, `serde_json`, `uuid`. |
| `desktop/myelin-desktop/src/lib.rs` | 135 | Digest-bound approval and UI state library. Unknown badge input defaults to enforced and the support bundle accepts an arbitrary report string. No desktop application entry point. |
| `docs/adr/0001-kernel-work-governance.md` | 17 | Records evidence and rollback requirements for new kernel work. No custom kernel change was necessary to explain the baseline gaps. |
| `docs/decisions.md` | 16 | Records ten choices including NixOS/Nix and an x86-64/aarch64 target. Its distribution choice disagreed with the LFS manifest. A decision record does not validate either architecture. |
| `docs/invariants-oracle-map.md` | 31 | Lists 25 intended oracle IDs. Many names are absent as test functions, and some existing tests use a fake backend. See the invariant assessment. |
| `docs/threat-model.md` | 25 | Defines adversaries, intended mitigations and IPC contract. The process and socket boundaries described were absent from the binaries. |
| `rust-toolchain.toml` | 4 | Pins Rust 1.98.1, rustfmt and Clippy. It supplies no cross-toolchain or target system libraries. |
| `system/linux-backend/Cargo.toml` | 12 | Package `myelin-linux-backend` declares `chrono`, `myelin-backend`, `myelin-resource`, `myelin-types`. |
| `system/linux-backend/src/lib.rs` | 222 | Baseline Linux adapter inferred enforcement from procfs/sysfs, kept Domain generations in a map, and returned success for absent execution and teardown work. |
| `system/myelind/Cargo.toml` | 27 | Package `myelind` declares `chrono`, `myelin-api`, `myelin-audit`, `myelin-backend`, `myelin-core`, `myelin-domain`, `myelin-identity`, `myelin-linux-backend`, `myelin-policy`, `myelin-privileged-helpers`, `myelin-resource`, `myelin-store`, `myelin-types`, `serde`, `serde_json`. Binary target `myelind`. |
| `system/myelind/src/lib.rs` | 329 | In-process coordinator constructs T1 signer and T2 verifier under T0. Cached command results can be returned before principal checks. Backend, memory and DB writes lack a shared commit boundary. |
| `system/myelind/src/main.rs` | 28 | Opens the store and creates a daemon, then exits. No socket listener, systemd readiness notification or supervision loop. |
| `system/privileged-helpers/Cargo.toml` | 18 | Package `myelin-privileged-helpers` declares `ed25519-dalek`, `hex`, `myelin-core`, `myelin-policy`, `myelin-types`, `serde`. Binary target `myelin-t2-helper`. |
| `system/privileged-helpers/src/lib.rs` | 99 | Verifies signed bundle digest, caller tier argument and Domain ID. No Linux operations or independently authenticated service transport. |
| `system/privileged-helpers/src/main.rs` | 9 | Prints readiness/check output and exits. It never listens for an authenticated request. |
| `system/service-units/myelin-firstboot.service` | 12 | Oneshot redirects probe output directly to a final file. A failed run can leave a partial file that suppresses retry. No boot integrity verification. |
| `system/service-units/myelin-t1-policy.service` | 14 | ExecStart invokes the status CLI and exits. This unit cannot issue or revoke policy tokens. |
| `system/service-units/myelin-t2-helper.service` | 13 | Runs the short-lived helper as root with a broad capability bounding set. There is no actual T1-to-T2 channel. |
| `system/service-units/myelind.service` | 17 | Declares Type=notify for a binary that exits without notifying systemd. The state directory has no declared writable exception under ProtectSystem=strict. |
| `tests/invariants/Cargo.toml` | 54 | Package `myelin-invariant-tests` declares `chrono`, `ed25519-dalek`, `myelin-api`, `myelin-architecture`, `myelin-artifact`, `myelin-audit`, `myelin-backend`, `myelin-capabilities`, `myelin-compiler`, `myelin-context`, `myelin-core`, `myelin-desktop`, `myelin-domain`, `myelin-evaluation`, `myelin-evidence`, `myelin-evolution`, `myelin-generation`, `myelin-harness`, `myelin-identity`, `myelin-kernel`, `myelin-linux-backend`, `myelin-llm`, `myelin-memory`, `myelin-org`, `myelin-package`, `myelin-policy`, `myelin-privileged-helpers`, `myelin-recovery`, `myelin-release`, `myelin-reputation`, `myelin-resource`, `myelin-semantic`, `myelin-spawn`, `myelin-state`, `myelin-store`, `myelin-tools`, `myelin-transaction`, `myelin-transport`, `myelin-types`, `myelin-verification`, `myelin-web`, `myelin-workspace`, `myelind`, `proptest`, `rand`, `serde_json`. |
| `tests/invariants/tests/oracles.rs` | 588 | Fourteen cases cover pure rules, a fake Domain backend and in-memory store. Lifecycle and canary results here cannot attest to a live kernel. |
| `tests/invariants/tests/phases_2_to_5.rs` | 262 | Five cases include a real Linux socket pair, temporary workspace files and local artifact signatures. Egress and generation tests remain library-level. |
| `tests/invariants/tests/phases_6_to_13.rs` | 404 | Six grouped cases exercise runtime and release models. No real update repository, boot-chain measurement, desktop session or agent process is exercised. |
