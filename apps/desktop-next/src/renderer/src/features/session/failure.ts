// What to say under a turn that failed, where the engine's words name the wrong thing or a page this app does not have.

export interface Failure {
  words: string
  /** The fix is typed in a terminal. */
  terminal?: boolean
  /** The fix is a sign-in, in Settings › Agents and plans. */
  signIn?: true
  /** Nothing broke: the plan is used up, and the bar over the message box says what comes next. */
  waits?: true
}

export function failureOf(error: string): Failure | undefined {
  // Claude Code's own words at the plan's limit, with a clock time as a number behind them. The bar says when it resets.
  if (/^Claude AI usage limit reached(\|\d+)?$/.test(error)) return { words: 'The usage limit of your Claude plan is reached.', waits: true }
  // `accounts::dir` of the engine. An open session can go on with another account.
  const gone = /^That (\w+) account is no longer on this computer\./.exec(error)?.[1]
  if (gone) return { words: `The ${gone} account of this session is no longer on this computer. Pick another account next to the model, then send your message again.` }
  // It names the command to type, with an address in it, so it must not count as words for engineers.
  const missing = /^((?:Claude Code|Codex|[A-Z][\w ]{1,30}) is not installed on this) machine\. Install it with `([^`\n]+)`/.exec(error)
  if (missing) return { words: `${missing[1]} computer. Open a terminal, run \`${missing[2]}\`, then send your message again.`, terminal: true }
  if (/unknown option '--/.test(error)) return { words: /Codex/.test(error) ? 'Codex on this computer is too old for this app. Update it, then send your message again.' : 'Claude Code on this computer is too old for this app. Open a terminal, run `claude update`, then send your message again.', terminal: true }
  // The engine adds the folder only when it is not there (nexus-workbench lib.rs, "Could not start").
  const folder = /^Could not start .+? in (.+)\.$/m.exec(error)?.[1]
  if (folder) return { words: `The folder ${folder} no longer exists. Restore it, then send your message again.` }
  const agent = /^(Claude Code|Codex)\b.* is signed out\. Open Settings/.exec(error)?.[1] ?? (/Please run \/login/.test(error) ? 'Claude Code' : undefined)
  if (agent) return { words: `${agent} is signed out on this computer. Sign in, then send your message again.`, signIn: true }
}
