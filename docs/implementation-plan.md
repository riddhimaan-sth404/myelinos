# MyelinOS implementation plan

1. Reproduce the December 4 installed-guest failures on a copy of the VirtualBox diagnostic disk. Inspect its actual desktop profile, PAM stack, user services and generated GLib data. Apply the same repair during image assembly. Verify a stable visible greeter and review the current boot journal.
2. For phases 0â€“2, reconcile the contracts and the invariant map with authenticated daemon and helper operations. Exercise identity binding, revocation, native process isolation and resource limits on a Linux guest.
3. For phases 3â€“5, exercise filesystem confinement and quotas, immutable artifact publication, concurrent generation changes, interrupted transactions, restart and rollback.
4. For phases 6â€“9, connect persistent agent execution to those platform controls. Exercise cancellation, restart, context access, bounded delegation and independent verification against the section 57 integrated acceptance test.
5. For phases 10â€“12, expose the verified workflows in the CLI and desktop, then verify repeatable images, installation, signed updates, recovery and compatibility. Record actual guest results against each phase exit criterion.
6. Evaluate phase 13 kernel proposals individually against the evidence and rollback criteria in section 55. Track conditional research separately from required functionality.

The existing gap inventory is in [the architecture audit](audit.md). The phase exit criteria in [the architecture](architecture-v0.1.md) govern acceptance.

## Section 5 core objects in the current implementation

| Object | Current evidence | Missing from the installed platform |
| --- | --- | --- |
| Principal | `myelin-identity` defines principals. The live diagnostics socket obtains Linux peer credentials. | Durable principal enrollment, grants and revocation enforced across live T0, T1 and T2 processes. |
| Domain | Lifecycle records and backend contracts exist. On restart, the daemon reconciles persisted Domains against the backend. It records missing Domains as degraded, invalidates prior canary evidence, advances the generation and commits the audit event with the state. | Starting a supervised workload with enforced controls and recovering a real interrupted workload. The native start method currently returns an error. |
| Resource | Resource budgets, accounting types and metrics exist. | Applying and observing per-Domain CPU, memory and PID limits and enforcing access to managed resources. |
| Environment | Environment manifests and on-disk package profiles exist. GNOME uses a mounted desktop profile. | Reproducing a declared dependency closure and binding it to an authorized execution. |
| Workspace | Filesystem operations and reviewable change sets are implemented in a Rust library. | A live authenticated workspace lifecycle with enforced quotas and independently verified confinement. |
| Project | The Linux daemon authenticates Unix socket peers and exposes owner-scoped project creation and listing. SQLite preserves records and local principal IDs across restarts. | Account lifecycle and UID reuse handling, task and evidence references, and validation against the referenced services. |
| Artifact | Package installation writes content-addressed blobs and checks supplied digests. | Complete provenance and trusted publication across all artifact producers. |
| Generation | New package generations retain a profile manifest. The rollback test restores the earlier package set while preserving the desktop overlay. | Crash-consistent activation, migration or reconciliation of pre-manifest generations, and booting a verified system generation. |
| Transaction | SQLite atomically commits a Domain record, event and outbox row. The in-memory coordinator marks a completed step compensated only after its inverse reports success. It keeps pending steps visible as recovery required. | Durable multi-service intent, recovery of interrupted steps and commit-time authority checks across services. |
| Snapshot and recovery point | SQLite-backed snapshots survive reopening the recovery store. Restore checks the current workspace write policy, applies typed quota-checked writes and reports possible partial completion. It retains the current revocation epoch and reports external effects. | Wire snapshot and recovery operations into the authenticated service, obtain consistency evidence from workload supervision and execute crash-injection tests on the guest. |

## December 4 implementation and acceptance evidence

| Area | Implemented and exercised | Remaining acceptance work |
| --- | --- | --- |
| GNOME login | The image builder compiles the schema, MIME and icon caches in the desktop profile. The profile creates desktop system accounts and temporary directories on first boot. The service manager passes the user runtime path and starts the unit permitting logins after loading the profile. The rebuilt ISO completed installation on an empty UEFI/QEMU disk and an isolated test account signed into GNOME Wayland without modifying the installed image. | Repeat on the declared hardware and BIOS matrix. The installer kernel still reports 15 writable/executable pages, and desktop services still emit optional integration warnings. |
| Platform audit | Platform and runtime event chains can each start at sequence 1. A migration test preserved a legacy platform record while appending a runtime record. The audit CLI opens its input read-only and returns failure for a missing database. | Independent writers, durable external anchors and crash/restart evidence for the integrated service. |
| Domain execution | The native backend rejects execution when workload isolation has not been demonstrated. A regression test exercises that refusal even for a degraded domain. The privileged helper uses a root-owned private socket directory. | The T1 service currently invokes a status command. The T2 service rejects requests. Implement a persistent authorized signer and typed enforcement, then demonstrate resource limits, process-tree teardown and denial evidence on the guest. |
| Package profiles | Refreshing package executable links preserves the desktop overlay. The package-store test checks that the overlay survives multiple installs. | Profile-wide atomic generation changes, reconstruction of package contents during rollback and authenticated release provenance. |
| Runtime and release | The workspace has runtime models and invariant tests. | Demonstrate section 57 with the native backend, then exercise the persistent agent, evaluation and release workflows across restarts. |

The image builder now preserves the LFS TPM udev rule when both desktop and base layers ship it. The desktop rule uses a builtin that the early LFS udev daemon lacks.

On Linux, `myelin project create NAME` creates a project and `myelin project list` lists projects associated with the calling UID. Use `--json` for machine-readable records and reuse a project creation UUID with `--request-id` to retry an interrupted request. The daemon stores this index in its private state directory. Distinct Unix UIDs are isolated in this prototype. Account deletion and recreation with the same UID still require an explicit principal lifecycle design.

The module-free kernel selects the aligned ITS thunk mitigation, but its executable-memory helper skips restoring read-only permissions when the ROX cache is unavailable. A diagnostic patch reduced the final QEMU scan from 15 writable/executable pages to zero. The earlier permission-transition warning persisted. The installer still uses the pinned base kernel. [Kernel change proposal](adr/0002-its-thunk-permissions.md)

## Section 57 verification status

| Criteria | Evidence and remaining work |
| --- | --- |
| 1–3 · Request, authorization and Domain creation | Orchestrator tests exercise typed requests and grants. Admission events record the principal, request ID and policy outcome. The live daemon needs a Domain endpoint integrated with the separate policy authority and privileged helper. |
| 4–7 · Execution, kernel observations and limits | A standalone Linux service test verified a 64 MiB memory limit, 16-task limit, 25 percent CPU quota, loopback-only network, denied access to the host shadow file, hidden KVM device, zero effective capabilities and no-new-privileges. The test invoked systemd directly. Myelin still needs an authorized launch, a workload-specific canary and process-tree supervision. |
| 8–9 · Audit and teardown | Admission and reconciliation events persist. The running workload's resource outcomes and verified teardown evidence require native execution. |
| 10 · Workspace recovery | The Linux suite exercises durable snapshots, read-only principal denial, confined file access and selective restore while preserving unrelated files and the current grant epoch. Writes resolve through directory descriptors and replace individual files atomically. Multiple files can partially restore, and workload writes still require a kernel-enforced storage quota. |
| 11 · Crash reconciliation | The live daemon reconciles a persisted Domain that is missing at startup and emits one durable loss event across repeated restarts. Fault injection during real launch, execution and cleanup requires native execution. |
| 12 · Minimal agent | The runtime still needs to drive the same authenticated live workload API. |
