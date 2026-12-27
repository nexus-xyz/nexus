// The commands of Nexus's own in a session's message box: each opens what a button or a menu elsewhere opens too. What
// they do is in features/session/commands.ts. A command of the agent with the same name is not offered beside it.

export interface OwnCommand {
  name: string
  hint: string
  /** Not in a side chat, which has no project, terminal or browser of its own. */
  main?: true
}

export const OWN: readonly OwnCommand[] = [
  { name: 'compact', hint: 'Summarize the conversation to free up space' },
  { name: 'clear', hint: 'New session with the same project and agent', main: true },
  { name: 'side', hint: 'Ask about this session in a side chat', main: true },
  { name: 'model', hint: 'Choose a model', main: true },
  { name: 'effort', hint: 'Choose how hard it thinks', main: true },
  { name: 'permissions', hint: 'Choose what it may do without asking', main: true },
  { name: 'context', hint: "How much of the agent's context is used" },
  { name: 'rename', hint: 'Rename this session', main: true },
  { name: 'terminal', hint: 'Open a terminal in its folder', main: true },
  { name: 'browser', hint: 'Open the Browser', main: true },
  { name: 'restart', hint: 'Restart the agent. The conversation stays', main: true },
  { name: 'status', hint: "The agent's account and connections" },
  { name: 'mcp', hint: 'Your MCP servers', main: true },
  { name: 'help', hint: 'All keyboard shortcuts', main: true },
]
const own = new Set(OWN.map(({ name }) => name))
export const isOwn = (name: string) => own.has(name)

/** `/rename Fix the oven` in its parts. Undefined for a message that is not a command of Nexus's own. */
export function ownCommand(text: string): { name: string; words: string } | undefined {
  const [, typed = '', words = ''] = /^\/([a-z]+)(?:\s+([\s\S]+))?$/.exec(text.trim()) ?? []
  const name = typed === 'btw' ? 'side' : typed
  // Only three of them take words. "/model of the oven" is a message.
  return isOwn(name) && (!words || name === 'rename' || name === 'compact' || name === 'side') ? { name, words: words.trim() } : undefined
}
