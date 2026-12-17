# NELRoot runtime provider

CloudForge integrates the first-party [NELRoot](https://github.com/Reaccionador2Jeje/NELRoot)
engine as a host-local Linux execution capability. NELRoot is not a VM provider,
a Cloudflare Worker runtime, or a remote compute fleet. A CloudForge community
node may use NELRoot when the binary and required host capabilities are present.

## Capability contract

The Node Agent runs exactly:

```sh
nelroot engine status --json
```

The executable defaults to `nelroot`; operators may set
`CLOUDFORGE_NELROOT_BIN` to an absolute executable path. CloudForge requires
status schema version 1 and the boolean `guest_execution.available`. It records
the backend and same-architecture constraint when present. The probe is
read-only: it does not pull images, create server definitions, start shells,
or execute guest commands.

Run the local report with:

```sh
cloudforge-node-agent --nelroot-preflight
```

The report always sets `workload_execution_enabled: false`. A positive
NELRoot host capability is not proof of a security boundary, tenant isolation,
network isolation, PID supervision, persistent workspace support, or safe
multi-tenant operation.

## Execution boundary and rollout

The first integration milestone is capability discovery and truthful provider
reporting. Public tenant workloads remain disabled. Before enabling them,
CloudForge must implement and review all of the following:

1. Authenticated node enrollment and revocation, with verified transport and
   node-scoped authorization.
2. A provider-neutral workload lifecycle and scheduler with idempotent jobs.
3. A fixed operation protocol; never accept arbitrary host executable paths,
   shell fragments, or environment overrides from browser requests.
4. Per-workload filesystem ownership, resource limits, process supervision,
   cleanup and quota accounting.
5. Network isolation and an explicit inbound/outbound networking policy.
6. Image provenance, checksum/signature verification and architecture matching.
7. Terminal session brokering with short-lived, origin-bound tickets and
   bounded input/output.
8. Integration tests on supported Linux kernels, including fail-closed behavior
   when user/mount namespaces or required capabilities are unavailable.

NELRoot's current native chroot and rootless namespace launchers have different
privilege and isolation properties. CloudForge must consume the explicit
capability report and must not silently fall back between backends. In
particular, a chroot launch is not a sandbox. The rootless launcher may still
fail when kernel policy denies namespaces or mounts.

## Product status

The API provider catalog reports NELRoot as `preflight_only`. This means the
integration can describe and probe a local NELRoot installation; it does not
mean CloudForge can currently create a public Linux shell. QEMU/KVM remains a
separate planned VM provider.
