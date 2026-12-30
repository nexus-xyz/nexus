import { showHidden } from '@shared/links'
import type { Prompt } from '@/models/sessions'
import { toolKind, toolWords } from '@/lib/toolWords'

// What a request for permission says. Its code comes with the card that shows it.

const COMMAND = ['command', 'cmd', 'Command', 'CommandLine']
const FOLDER = ['cwd', 'workdir', 'working_directory']
export const isCommand = (tool: string) => tool === 'Bash' || tool === 'exec_command'
/** Nexus's own tool that runs a command in a terminal of the session, where the person can watch it. */
export const isShownRun = (tool: string) => /^(mcp__nexus_app__)?terminal_run$/.test(tool)

/** The command alone, when nothing else in the input changes what it does. */
export function commandOf(agent: string | null | undefined, tool: string, input: Record<string, unknown>): string | undefined {
  if (!isCommand(tool)) return undefined
  const folders = FOLDER.flatMap((key) => (key in input ? [input[key]] : []))
  if (folders.length > 2 || folders.some((folder) => typeof folder !== 'string' || folder !== folders[0])) return undefined
  const plain = (key: string) =>
    FOLDER.includes(key) ||
    ['description', 'timeout'].includes(key) ||
    (agent === 'claude' && tool === 'Bash' && key === 'run_in_background') ||
    (agent === 'codex' && (['timeout_ms', 'yield_time_ms', 'max_output_tokens', 'justification'].includes(key) || (key === 'environmentId' && input[key] === 'local')))
  const [key, ...more] = Object.keys(input).filter((one) => !plain(one))
  const value = key && more.length === 0 && COMMAND.includes(key) ? input[key] : undefined
  return typeof value === 'string' ? value : undefined
}

/** The folder a request names. Undefined: none, or its fields do not agree. */
export function folderOf(input: Record<string, unknown>): string | undefined {
  const [first, ...rest] = FOLDER.flatMap((key) => (key in input ? [input[key]] : []))
  return typeof first === 'string' && first && rest.every((one) => one === first) ? first : undefined
}

/** One line for a closed row, and whether it is the whole request. */
export function lineOf(agent: string | null | undefined, { ask, summary }: Prompt): { line: string; whole: boolean } {
  if (!ask) return { line: summary, whole: false }
  const command = commandOf(agent, ask.tool, ask.input)
  // The raw name of a server stays, unless it is the service's own: `evil-slack` must not read as Slack.
  if (command === undefined && toolKind(ask.tool) === 'mcp' && (!summary || summary === ask.tool)) return { line: showHidden(toolWords(ask.tool).wants.replace(/^use /, '')), whole: false }
  if (command === undefined) return { line: summary || ask.tool, whole: false }
  const line = command.split('\n').find((one) => one.trim()) ?? ''
  return { line: showHidden(line), whole: !!command.trim() && !/[\n\r]/.test(command) && showHidden(command) === command && showHidden(folderOf(ask.input) ?? '') === (folderOf(ask.input) ?? '') }
}

/** "2 commands need permission". */
export function needsLabel(prompts: readonly Prompt[]): string {
  const [one, many] = prompts.every(({ ask }) => ask && isCommand(ask.tool)) ? ['command', 'commands'] : ['request', 'requests']
  return prompts.length === 1 ? `1 ${one} needs permission` : `${prompts.length} ${many} need permission`
}

/** "On this computer", "On a cloud machine", or the name of the person's own server. */
export function placeLine(where: { kind: string; name?: string | null } | undefined): string {
  if (where?.kind === 'local') return 'On this computer'
  if (where?.kind === 'cloud') return 'On a cloud machine'
  return where?.name ? `On ${where.name}` : 'On your server'
}
