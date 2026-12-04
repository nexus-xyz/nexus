# Add a Nexus credential

This guide helps Nexus developers add credentials for cloud machines and Desktop.
Update the list when a credential changes hands.

1. Add a kind to `Kind`, `Kind::ALL` and the exhaustive matches.
2. Add one file for the kind. Implement each method of `CredentialKind`.
3. Record who holds the credential, what it grants and when it expires.
4. Define the names as constants. Use those constants where code reads or writes the credential.
5. Update the hand-out list. Use fake values in tests.

## Hand-outs

File paths use the default host folder unless a path starts with `run/`.
The `run/` path is relative to the host folder.
The SSH key path is relative to Desktop's data folder.
The file mode applies on Unix.

The shared model slot uses the session token when Gateway returns one.
Otherwise the slot uses the machine key.
Claude Code uses `ANTHROPIC_AUTH_TOKEN`. Codex uses `NEXUS_API_KEY`.
Plan usage reports use `OTEL_EXPORTER_OTLP_LOGS_HEADERS`. OpenCode uses its own machine-key variable.

<!-- hand-outs:start -->
- `machine-key`
  - Host: file `~/.nexus/host/credentials` (0600)
  - Agent: file `~/.nexus/host/credentials` (0600)
  - Agent: file `run/nexus-cli.json` (0600), pointed to by `NEXUS_CONFIG`
  - Agent: model slot `ANTHROPIC_AUTH_TOKEN` (machine fallback)
  - Agent: model slot `NEXUS_API_KEY` (machine fallback)
  - Agent: model slot `OTEL_EXPORTER_OTLP_LOGS_HEADERS` (machine fallback)
  - Agent: env `NEXUS_OPENCODE_API_KEY`
  - Agent: env `NEXUS_MCP_TOKEN`
  - Agent: env `NEXUS_API_KEY`
- `agent-session`
  - Agent: model slot `ANTHROPIC_AUTH_TOKEN` (session token)
  - Agent: model slot `NEXUS_API_KEY` (session token)
  - Agent: model slot `OTEL_EXPORTER_OTLP_LOGS_HEADERS` (session token)
- `github-setup`
  - Host: memory
  - Host: git header
- `person-github`
  - Device: keychain `cloud-github`
  - Device: header `x-nexus-github-token`
  - Host: provisioning request
  - Host: file `~/.nexus/host/agent.env` (0600)
  - Agent: env `GH_TOKEN`
  - Agent: env `GITHUB_TOKEN`
  - Host: GitHub CLI login
- `plan-sign-in-anthropic`
  - Device: keychain `cloud-claude`
  - Host: provisioning request
  - Host: file `~/.nexus/host/agent.env` (0600)
  - Agent: env `CLAUDE_CODE_OAUTH_TOKEN`
- `host-socket`
  - Host: file `~/.nexus/host/token` (0600)
  - Device: host socket hello
- `agent-link`
  - Agent: memory
- `machine-ssh-key`
  - Device: file `cloud/<machine-id>/id_ed25519` (0600)
- `loopback-grant`
  - Agent: env `NEXUS_APP_MCP_TOKEN`
  - Agent: env `NEXUS_MCP_APP_TOKEN`
  - Agent: env `NEXUS_MCP_LAUNCH_TOKEN`
  - Agent: env `NEXUS_BROWSER_TOKEN`
<!-- hand-outs:end -->

## Exclusions

- `NEXUS_CLOUD_SESSION` and `NEXUS_FENCING_TOKEN` identify the runner lease.
- `x-nexus-session` identifies the session.
- The person supplies the values in their own `mcp.json`.
- The local payer keys in `apply_local_mcp` stay outside this list.
