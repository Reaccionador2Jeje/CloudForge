# CloudForge CLI

The `cloudforge` executable is the command-line client for the CloudForge
infrastructure control plane.

## Install from a local checkout

```bash
cargo install --path cli/cloudforge-cli
```

## Usage

```bash
cloudforge --help
cloudforge --api-url https://api.example.com status
cloudforge login --email operator@example.com
cloudforge whoami
cloudforge system info
cloudforge system components
cloudforge instances list
cloudforge nodes list
cloudforge logout
```

Set `CLOUDFORGE_API_URL` to select an API endpoint without repeating
`--api-url`. If neither is set, the CLI uses
`http://127.0.0.1:8080` for local development.

Login prompts for the password without echoing it. The bearer session and API
URL are saved in the operating system's user configuration directory. On Unix,
the configuration file is set to mode `0600`. Logout revokes the server-side
session before clearing the saved token.

The CLI only exposes API operations implemented by the current CloudForge
Gateway. Listing instances and nodes requires an authenticated session and
appropriate RBAC permissions. Instance metadata is not a running VM, and the
CLI does not claim to provision workloads.
