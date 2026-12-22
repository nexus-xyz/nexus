# Limit what agents may do on managed computers

An administrator can set the highest permission mode a Code session may run in. Nexus applies it to every agent it
starts, so one setting covers them all, whichever agent a person picks.

## Set the limit

The value is a mode's id. From least to most access:

| Value | Name | What the agent may do |
| --- | --- | --- |
| `plan` | Plan only | Read and plan. It changes nothing. |
| `default` | Ask first | Ask before it edits files or runs commands. |
| `acceptEdits` | Auto-accept edits | Edit files on its own. It asks before other commands. |
| `auto` | Auto | Run without asking. A safety check reviews each action. |
| `bypassPermissions` | Full access | Run without asking. |

The mode menu may show an agent's own words, such as "Manual" for `default` in Claude Code.

Set it in any of these places. When more than one sets it, the lowest mode holds.

- macOS configuration profile, domain `xyz.nexus.mac`: the text `MaxPermissionMode`.
- Windows Group Policy, `HKLM\Software\Policies\Nexus`: the `REG_SZ` value `MaxPermissionMode`.
- The managed JSON file, which only an administrator should be able to write:
  - macOS: `/Library/Application Support/Nexus/managed.json`
  - Windows: `%ProgramData%\Nexus\managed.json`
  - Linux: `/etc/nexus/managed.json`

```json
{ "maxPermissionMode": "default" }
```

Nexus reads the limit when it starts. Restart the app, and its background service if it keeps agents running, after a
change.

## What happens to sessions

- A person who starts a session in a higher mode, or switches to one, is refused and told why.
- A session saved in a higher mode runs within the limit the next time it starts. Its transcript says so.
- A subsession, a scheduled session and a bot run on this computer start within the limit.
- A custom ACP agent uses its own permission settings, which Nexus cannot lower. It does not start or resume under a limit
  below `bypassPermissions`, and the agent picker leaves it out.

A value that names no mode, or a managed file that Nexus cannot read, counts as `plan`. Nexus logs the reason.

## What it does not cover

The limit applies to sessions that Nexus runs on this computer. It does not apply to an agent that a person starts
outside Nexus or with `nexus claude` and the like, or to a cloud machine without its own managed file. To cover those,
use the agent's own managed settings too.
