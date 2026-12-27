import type { CloudMachine } from '@shared/rest/cloud'
import type { Line } from './words'

// Why a session's start failed, and what to do about it. The machine told it; its own words are for engineers. Pure.

/** By the step that ran when the time was up. */
const LATE: Record<string, string> = {
  machine: 'No machine came up in that time.',
  connect: "The machine didn't answer.",
  code: 'The machine was still downloading the code.',
  setup: "The project's setup script was still running.",
  agent: "The agent didn't answer.",
}
const BROKE: Record<string, [string, string]> = {
  code: ["The session didn't start: its code couldn't be downloaded", 'Check that Nexus can open the repository on GitHub, then start again.'],
  setup: ["The session didn't start: the project's setup failed", 'Fix the setup, then start again.'],
}

/** The line of a session that failed before its agent ran. No machine: the server has none for it any more. */
export function notStarted(machine: CloudMachine | undefined): Line {
  const failed = (text: string, detail: string, raw?: string): Line => ({ tone: 'failed', text, detail, raw })
  if (!machine) return failed("The session didn't start: its machine is gone", 'Starting again uses a new one.')
  const { error, failure: { code, step = '' } = {} } = machine
  if (code === 'start_timed_out') return failed(`The session didn't start within ${/within (\d+) minutes/.exec(error)?.[1] ?? 30} minutes`, LATE[step] ?? 'Starting again uses a new machine.')
  if (code === 'out_of_capacity') return failed("The session didn't start: no machine is free right now", 'Start again in a few minutes.')
  if (code === 'runner_offline') return failed("The session didn't start: your organization's machine is offline", "Start again when it's back online.")
  if (code === 'runner_out_of_date') return failed("The session didn't start: your organization's machine needs an update", 'Ask an admin to update Nexus on it.')
  const [text, detail] = BROKE[step] ?? ["The session didn't start: something went wrong on its machine", 'Starting again uses a new one.']
  return failed(text, detail, error || undefined)
}
