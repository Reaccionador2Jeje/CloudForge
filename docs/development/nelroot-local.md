# Local NELRoot development

Install the first-party NELRoot CLI on a supported Linux node, then verify its
machine-readable status:

```sh
nelroot engine status --json
```

Build CloudForge and run its read-only integration probe:

```sh
cargo build -p cloudforge-node-agent
cargo run -p cloudforge-node-agent -- --nelroot-preflight
```

To use a non-default executable path:

```sh
CLOUDFORGE_NELROOT_BIN=/opt/nelroot/bin/nelroot \
  cargo run -p cloudforge-node-agent -- --nelroot-preflight
```

The command only requests engine status. It does not start an environment or
accept tenant work. The JSON report is diagnostic output, not a node enrollment
credential or an authorization token. A report with `execution_available: true` means only that
NELRoot reports a plausible local host execution context. It does not certify
sandboxing or enable CloudForge workload execution.
