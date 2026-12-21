# Scheduled sessions from a terminal

Read this before you list, run, pause or delete a scheduled session of Nexus for desktop.
A schedule starts a session with its prompt on a project: every N minutes, at a time on chosen weekdays, or only when started.
The person manages schedules in Settings, under Projects and worktrees.

## Commands

`nexus schedules` reaches every project's schedules through Outside access, as `nexus sessions` does.

```sh
nexus schedules list                # id, on or off, times and next run
nexus schedules list --project .    # one project's
nexus schedules show <id>           # prompt, agent, mode, times and daily cap
nexus schedules history <id>        # recent runs: when, trigger, status and session
nexus schedules run <id>            # Run now, within the daily cap
nexus schedules pause <id>
nexus schedules resume <id>         # the person only, on a terminal
nexus schedules delete <id> --yes
```

- Times are in the computer's time zone, and each time names the zone.
- `--json` gives each command's answer as JSON.
- An id is the schedule's `s_…` id, or its start when only one id starts that way.

## What you may do

- A pause always works, also from a session. Pause a schedule when the person asks you to stop it.
- Never turn a schedule on. `resume` shows the person what the schedule runs and asks them on a terminal.
  It refuses without a terminal and in a session.
- `run` and `delete` act as the person, so they refuse in a session too. Ask the person to run them.
- Add a schedule with the `schedule_session` tool. A schedule an agent adds stays within that agent's permission mode.

## Not routines

`nexus routines` are the assistant's morning briefs in Gateway. They are not scheduled Code sessions.
See `slack-and-inbox` for routines.
