# The machine runner

This guide is for the person who runs Nexus machines in their company's own cloud account.
It describes `nexus runner` and the dispatch script you write for it.

## How it works

1. You run `nexus runner <dispatch-script>` in your cloud account, under systemd or as a container.
2. The runner opens one outbound connection to Nexus and waits for jobs.
3. Nexus sends three kinds of job: `start`, `sleep` and `delete` a machine. To wake a machine, Nexus sends `start`.
4. For each job, the runner runs your script once. The script reads the job from environment variables.
5. On `start`, your script boots the machine and runs `nexus-host bootstrap` inside it with the bootstrap token.

Nexus never holds your cloud keys and never connects into your network.

## Run it

```sh
NEXUS_RUNNER_TOKEN=nxr_… nexus runner /opt/nexus/dispatch.sh
```

Create the token in your organization's settings.
It is shown once.
The runner does not start without it.

| Flag | Meaning |
| --- | --- |
| `--name` | The name settings show for this runner. Default: the computer's name. |
| `--concurrency` | Jobs at once. Default: 8. |
| `--url` | Nexus's address. Default: `NEXUS_GATEWAY`, else the address you logged in to. |
| `--json` | Print one JSON object per line on stdout. |

The runner reconnects by itself.
It waits 1 second, then doubles the wait up to 30 seconds, and adds up to 25% at random.
When all slots are busy, the runner rejects a new job at once, and Nexus sends it to another runner.
You can run more than one runner for the same provider.
Because Nexus sends each job to one runner, your script must find a machine by its id, never from state on its own disk.

## The script's input

The script takes no arguments.
It inherits the runner's own environment, so `AWS_PROFILE`, `GOOGLE_APPLICATION_CREDENTIALS` and the like work as on a CI runner.
The runner removes `NEXUS_RUNNER_TOKEN`: the script never sees it.
The job's variables below override any inherited variable of the same name.
A variable that does not apply to the job is not set: a `sleep` never gets `NEXUS_BOOTSTRAP_TOKEN`, even if the runner has one.
Ignore any variable you do not know: new optional ones can appear.

| Variable | Jobs | Meaning |
| --- | --- | --- |
| `NEXUS_CONTRACT` | all | The contract version. Today: `1`. |
| `NEXUS_JOB` | all | `start`, `sleep` or `delete`. |
| `NEXUS_JOB_ID` | all | Unique per job. The same job can arrive twice with the same id. |
| `NEXUS_MACHINE_ID` | all | Nexus's id for the machine. Use it as the machine's name or tag. |
| `NEXUS_MACHINE_SIZE` | start | A Nexus Cloud size name. Map it to an instance type. |
| `NEXUS_IMAGE_VERSION` | start | The Nexus image release to boot. |
| `NEXUS_SNAPSHOT_ID` | start, sleep | Optional. Start from this saved copy, or save to it on sleep. |
| `NEXUS_BOOTSTRAP_TOKEN` | start | A short-lived, single-use token for the machine. |
| `NEXUS_URL` | start | Nexus's address, for `nexus-host bootstrap`. |

What each job does:

- `start`: create the machine if it does not exist, start it if it is stopped, and do nothing if it runs.
  Then make sure `nexus-host bootstrap` runs inside it, detached, with `NEXUS_BOOTSTRAP_TOKEN`, `NEXUS_URL` and
  `NEXUS_MACHINE_ID` set. Exit when the machine is booting.
- `sleep`: stop the machine and keep its disk. If `NEXUS_SNAPSHOT_ID` is set and your platform can, save a copy under that id.
- `delete`: remove the machine and its disk.

Every job must be safe to run twice.
A `start` on a running machine, a `sleep` on a stopped or missing one, and a `delete` on a missing one all exit `0`.

## The script's output

| Exit code | Meaning |
| --- | --- |
| `0` | Done. |
| `75` | Try later: no capacity, quota or rate limit. |
| `64` | The script does not understand the job. |
| anything else | Failed. |

The runner stops a job that runs too long: after 5 minutes, or 10 for a `sleep` that saves a snapshot.
It sends SIGTERM, then SIGKILL 10 seconds later, and reports exit `75`.

A script can print one line that starts with `nexus-result`, a space and a JSON object.
Every field is optional:

- `ref`: your cloud's id for the machine.
- `code`: `out_of_capacity`, `quota_exceeded`, `rate_limited`, `image_not_found`, `invalid_size` or `permission_denied`.
- `message`: one sentence for the person.
- `disk` and `memory`: `kept` or `lost`, after a sleep.

The runner keeps all output in its own log.
It sends the last 64 KB to Nexus.
It removes the bootstrap token's value from both.
Do not print other secrets.

## An example

[`dispatch-example.sh`](dispatch-example.sh) shows the whole contract and creates nothing.
Run it to see a runner work end to end, then replace each `echo` with calls to your cloud's CLI.
