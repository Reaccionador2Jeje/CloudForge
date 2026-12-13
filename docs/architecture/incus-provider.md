# Incus compute provider

## Status

Incus is the first officially adopted external compute provider for CloudForge.
The integration is additive: the existing QEMU/libvirt planning and preflight
code remains available and is not replaced.

## Adapter boundary

The first adapter milestone is intentionally read-only. The Node Agent invokes
the local Incus CLI with fixed arguments and forces the local Unix socket via
`--force-local`. It does not accept a remote name, shell command, or arbitrary
arguments from API callers.

The `incus-preflight` binary checks:

- Incus client availability and version.
- Reachability of the local Incus daemon.
- Ability to read the instance inventory as JSON.
- Number and basic metadata of existing instances.
- Presence of `/dev/kvm`, reported separately as a signal for VM support.

Run the read-only report with:

```bash
cargo run -p cloudforge-node-agent --bin incus-preflight
```

The command returns JSON schema version 1 and exits with code 2 when the
provider is not ready. An available Incus daemon does not by itself guarantee
that virtual machines can run: KVM availability is reported separately.
Incus containers may be available even when KVM is not.

## Security and execution boundary

This milestone does not create, start, stop, delete, or modify instances. It
does not create storage pools, configure networks, change host permissions,
expose the Incus socket, or send commands over the network. The local Incus
socket is a privileged interface; the agent must not be granted unrestricted
access until a narrowly scoped privileged-operation design and audit trail
have been reviewed.

Lifecycle execution remains disabled until CloudForge has trusted node
enrollment and mTLS, tenant authorization, typed allowlisted operations,
audit events, scheduler reservations, managed storage, network isolation,
and recovery/reconciliation tests.

## Future provider contract

The `providers::ComputeProvider` trait defines a common read-only health
contract. Future adapters can implement the same contract without changing
tenant-facing instance models. Incus is the first adapter; QEMU/libvirt remains
an existing independent host integration. Provider-neutral lifecycle methods
will be introduced only with the security and infrastructure gates above.
