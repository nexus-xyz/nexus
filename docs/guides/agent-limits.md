# Limit what agents may do on managed computers

An administrator can set the highest permission mode a Code session may run in, and the agents that may run. Nexus
applies both to every session it starts, so one policy covers every agent.

## Set the highest permission mode

The value is a mode's id. From least to most access:

| Value | Name | What the agent may do |
| --- | --- | --- |
| `plan` | Plan only | Read and plan. It changes nothing. |
| `default` | Ask first | Ask before it edits files or runs commands. |
| `acceptEdits` | Auto-accept edits | Edit files on its own. It asks before other commands. |
| `auto` | Auto | Run without asking. A safety check reviews each action. |
| `bypassPermissions` | Full access | Run without asking. |

The mode menu may show an agent's own words, such as "Manual" for `default` in Claude Code.

## Set the allowed agents

The value names agents by id: `claude`, `codex`, `nexus`, `antigravity`, `opencode`, `grok`, and `acp` for the ACP
agents a person adds. When it is set, no other agent starts.

## Where to set them

Set them in any of these places. When more than one sets a limit, the lowest mode holds, and an agent must be allowed
by each.

- macOS configuration profile, domain `xyz.nexus.mac`: the texts `MaxPermissionMode` and `AllowedAgents`. Put commas
  between agents.
- Windows Group Policy, `HKLM\Software\Policies\Nexus`: the `REG_SZ` values `MaxPermissionMode` and `AllowedAgents`.
- The managed JSON file, which only an administrator should be able to write:
  - macOS: `/Library/Application Support/Nexus/managed.json`
  - Windows: `%ProgramData%\Nexus\managed.json`
  - Linux: `/etc/nexus/managed.json`

```json
{ "maxPermissionMode": "default", "allowedAgents": ["claude", "codex"] }
```

Nexus reads the limits when it starts. Restart the app, and its background service if it keeps agents running, after a
change.

To check a computer, run `nexus policy status` on it. It prints the limits in effect and the file or policy that sets
each one. It exits with 1 when it cannot read part of the policy. `--json` prints the same for a script.

## What happens to sessions

- The app shows the modes above the limit as locked, with the limit under them. New sessions start within it. It
  lists only the allowed agents.
- A person who asks for a higher mode another way is refused and told why.
- A session saved in a higher mode runs within the limit the next time it starts. Its transcript says so.
- A subsession, a scheduled session and a bot run on this computer start within the limit.
- A custom ACP agent uses its own permission settings, which Nexus cannot lower. It does not start or resume under a limit
  below `bypassPermissions`, and the agent picker leaves it out.
- A session of an agent that is not allowed does not start. Its history stays.

A mode Nexus does not know counts as `plan`. A list that names no agent it knows allows none. When Nexus cannot read a
managed file, no session starts. Nexus logs the reason.

## See what agents did

`nexus policy log` prints what agents did in the Code sessions on a computer. It reads the log that Nexus keeps there. Every
agent's actions read the same. It sends nothing. By default it goes back 7 days. `--since` takes `24h`, `30d` or a day.

With `--json` it prints one object per line, for a log collector:

```json
{"at":"2026-12-20T14:03:11.000Z","session":"5f0c…","agent":"claude","mode":"default","event":"tool","tool":"Bash","asked":true,"decision":"allow","decidedBy":"person","failed":false,"folder":"/work/app"}
```

| Field | Meaning |
| --- | --- |
| `event` | `tool` for a tool call, `limitApplied` when the limit lowered a session, `modeChanged` or `agentChanged`. |
| `mode` | The session's mode at the time. `null` for actions before a session's first mode change. |
| `asked` | Whether Nexus asked the person, in the conversation or in its terminal. When `false`, the agent acted under its mode and its own rules, or was refused before anyone was asked. `null` when Nexus has no record of it, which the table shows as Not recorded. One case is an agent that starts a session: Nexus asks on a card and does not save the answer. |
| `decision` | `allow`, `allowSession`, `deny`, or `expired` when nobody answered. |
| `decidedBy` | `person`, or `mode` when the session's mode answered for them. Plan only refuses every terminal command. |
| `failed` | Whether the call ended in an error. `null` when it has no result. |

The log has no messages, session titles or tool output. `--details` adds `target`, the command, path or address of each
call, which can hold private data. For a command that the person edited before they ran it, that is the command that ran.

Times are in UTC.

A person can delete a session, and its actions go with it. To keep a record, collect the log often. A session that the
limit refused to start is not in the log. The command exits with 1 when it cannot read part of the log, and says which.

The actions of custom ACP agents are not in the log. Nexus keeps their history apart from every other reader. When such
an agent ran in that time, the command says how many sessions are missing and exits with 1.

## What it does not cover

The limits apply to sessions that Nexus runs on this computer. They do not apply to an agent that a person starts
outside Nexus, or with `nexus claude` and the like. A cloud machine needs its own managed file. To cover those,
use the agent's own managed settings too.
