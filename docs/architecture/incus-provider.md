# Incus compute provider

## Status

Incus is the first officially adopted external compute provider for CloudForge.
The integration is additive: existing QEMU/libvirt planning and preflight
code remains available and is not replaced.

## Adapter boundary

The Node Agent invokes the local Incus CLI with fixed arguments and forces the
local Unix socket via `--force-local`. It does not accept a remote name, shell
command, or arbitrary Incus arguments.

The adapter currently supports:

- Read-only provider preflight and instance inventory.
- Explicit local `start`, `stop`, and `restart` operations for an existing
  instance.
- A fixed 30-second graceful-shutdown timeout for stop and restart.
- Conservative instance-name validation before any operation.

It deliberately does not support instance deletion, arbitrary command
execution, image downloads, storage-pool changes, network changes, or remote
Incus endpoints.

Run the read-only report with:

```bash
cargo run -p cloudforge-node-agent -- --incus-preflight
```

Run a lifecycle operation only on a node where the operator is authorized to
manage the local Incus daemon:

```bash
cargo run -p cloudforge-node-agent -- --incus-action start <instance-name>
cargo run -p cloudforge-node-agent -- --incus-action stop <instance-name>
cargo run -p cloudforge-node-agent -- --incus-action restart <instance-name>
```

The action command first checks that the instance exists in the local inventory.
It then invokes one fixed Incus subcommand; it never passes user input through
a shell. A successful operation returns JSON schema version 1. Invalid input,
missing instances, unavailable inventory, or a failed Incus command return a
non-zero exit code.

The preflight command returns JSON schema version 1 and exits with code 2 when
the provider is not ready. An available Incus daemon does not by itself
guarantee that virtual machines can run: KVM availability is reported
separately. Incus containers may be available even when KVM is not.

## Security boundary

These lifecycle commands are local operator tools, not a tenant-facing API.
Do not expose the local Incus Unix socket or this command interface directly
to the network. The Incus socket is a privileged interface, and any service
that invokes it must be protected by trusted node enrollment, authenticated
transport (mTLS), tenant authorization, strict resource ownership checks,
audit events, quotas, and recovery/reconciliation tests.

CloudForge must add those control-plane protections before enabling lifecycle
operations through its API or allowing untrusted tenants to request them.
The current local adapter does not provide tenant authorization or audit
persistence.

## Future provider contract

The `providers::ComputeProvider` trait defines a common read-only health
contract. Provider-neutral lifecycle methods will be introduced only after
CloudForge has a secure node-control protocol and a complete authorization
and audit design. Incus is the first adapter; QEMU/libvirt remains an existing
independent host integration.
