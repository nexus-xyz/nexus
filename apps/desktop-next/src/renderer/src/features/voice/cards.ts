import { cleanPrompt } from '@shared/links'
import { commandOf, folderOf } from '@/features/session'
import { clip, sentence } from './spoken'

// Voice answers a card (an approval, a question), behind "Answer cards by voice", off by default. A port of
// crates/nexus-desktop-voice/src/cards.rs, and never looser than it:
//
// - A low-risk approval (`voice`) takes a clear spoken verb. Anything else is asked again once, then left for the screen.
// - Any other approval (`confirm`) may be denied by voice. To approve it takes Touch ID too: voice alone never does.
// - Voice takes an answer to a command or an edit only after it said all of what runs, from the request itself and never
//   from its one-line summary. One it cannot say whole waits for the screen (`screen`), as does one that has to be read
//   in full, a plan, a private question, and several questions.
// - One open question takes free speech as its answer.

export interface Card {
  request: string
  tool: string
  summary: string
  input: Record<string, unknown>
  /** It asks something special of the app, such as a full review or a private field. Voice then never answers it. */
  special?: boolean
}
export type Tier = { kind: 'voice' | 'confirm' | 'screen' } | { kind: 'question'; question: string }
export type CardAnswer = { kind: 'allow'; confirm: boolean } | { kind: 'deny' } | { kind: 'text'; text: string }

/** The most characters of a request that voice says. */
const SAID = 120
const SHELLS = new Set(['Bash', 'exec_command'])
const READS = new Set(['Read', 'Glob', 'Grep', 'LS', 'NotebookRead', 'WebSearch'])
const EDITS = new Set(['Edit', 'MultiEdit', 'Write', 'NotebookEdit'])
/** Commands known to read or test only, by their first words. */
const SAFE = ['ls', 'pwd', 'cat', 'head', 'tail', 'wc', 'grep', 'rg', 'git status', 'git diff', 'git log', 'git show', 'cargo test', 'cargo check', 'cargo clippy', 'cargo build', 'cargo nextest', 'npm test', 'pnpm test', 'yarn test', 'pytest', 'go test']
/** What chains, redirects or substitutes commands: one of these, and a command is not proved safe. */
const CONTROL = /[;&|><`$\n\\]/
const RISKY = new Set('merge deploy delete rm rmdir push publish release pay payment payments charge invoice transfer password passwd credential credentials secret secrets token apikey api_key id_rsa id_ed25519 keychain sudo drop'.split(' '))
/** Hidden files and folders that hold credentials. */
const HIDDEN = ['.env', '.ssh', '.aws']

const text = (value: unknown) => (typeof value === 'string' ? value : '')

export function tierOf(card: Card): Tier {
  if (card.special || card.tool === 'ExitPlanMode') return { kind: 'screen' }
  if (card.tool === 'AskUserQuestion') {
    const questions = card.input.questions
    const only = Array.isArray(questions) && questions.length === 1 ? (questions[0] as Record<string, unknown> | null) : null
    const question = only?.isSecret === true ? '' : text(only?.question).trim()
    return question ? { kind: 'question', question } : { kind: 'screen' }
  }
  if ((SHELLS.has(card.tool) || EDITS.has(card.tool)) && saidOf(card) === undefined) return { kind: 'screen' }
  return { kind: lowRisk(card) ? 'voice' : 'confirm' }
}

/** What a command or an edit does, as voice says it. Undefined when that is not all of it, or cannot be heard. */
function saidOf(card: Card): string | undefined {
  if (EDITS.has(card.tool)) return heard(edited(card))
  const command = heard(commandOf(null, card.tool, card.input) ?? '')
  const folder = folderOf(card.input)
  // A folder that is named, but empty or in two ways.
  if (command === undefined || (folder === undefined && ['cwd', 'workdir', 'working_directory'].some((key) => key in card.input))) return undefined
  if (folder === undefined) return command
  const place = heard(folder)
  return place && `${command}, in ${place}`
}

const edited = ({ input }: Card) => text(typeof input.file_path === 'string' ? input.file_path : input.notebook_path)

/** The words when voice can say all of them: some, not too many, and no character that shows nothing. */
function heard(words: string): string | undefined {
  const said = words.trim()
  const { text: clean, hidden } = cleanPrompt(said)
  return said && !hidden && clean === said && [...said].length <= SAID ? said : undefined
}

function lowRisk(card: Card): boolean {
  if (risky(card.summary)) return false
  if (READS.has(card.tool)) return !['file_path', 'path', 'pattern'].some((key) => risky(text(card.input[key])))
  if (EDITS.has(card.tool)) return !risky(edited(card))
  return SHELLS.has(card.tool) && safeCommand(text(card.input.command))
}

function safeCommand(given: string): boolean {
  const command = given.trim()
  if (!command || CONTROL.test(command) || risky(command)) return false
  const words = command.split(/\s+/)
  return SAFE.some((safe) => safe.split(' ').every((word, at) => words[at] === word))
}

function risky(words: string): boolean {
  const lower = words.toLowerCase()
  return HIDDEN.some((part) => lower.includes(part)) || lower.split(/[^\p{L}\p{N}_]+/u).some((word) => RISKY.has(word))
}

// ---- What the person says to it

/** Words that carry no answer around the verb: "yes, approve it, please". "Yes" alone is not one. */
const FILLER = new Set(['yes', 'yeah', 'yep', 'please', 'it', 'that', 'this', 'one', 'nexus'])
const APPROVE = new Set(['approve', 'approved', 'allow', 'allowed'])
const DENY = new Set(['deny', 'denied', 'reject', 'decline', 'no', 'nope'])

/** The verb in a spoken answer: exactly one kind, with only filler around it. */
export function verbOf(said: string): 'approve' | 'deny' | 'unclear' {
  const words = said.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter((word) => word && !FILLER.has(word))
  if (words.length === 0) return 'unclear'
  if (words.every((word) => APPROVE.has(word))) return 'approve'
  return words.every((word) => DENY.has(word)) ? 'deny' : 'unclear'
}

// ---- What Nexus says of it

function what(card: Card): string {
  const said = sentence(saidOf(card) ?? clip(card.summary.trim(), SAID))
  return SHELLS.has(card.tool) ? `run: ${said}` : `use ${card.tool}: ${said}`
}

/** What will run, or what is asked. It names no answer word: the microphone may hear it back, and an echoed "deny" must not answer the card. */
export function readBack(card: Card, touchId: boolean): string {
  const tier = tierOf(card)
  switch (tier.kind) {
    case 'voice':
      return `The agent wants to ${what(card)} Should it go ahead?`
    case 'confirm':
      return `The agent wants to ${what(card)} ${touchId ? 'It needs Touch ID to go ahead.' : 'You need to answer this on the screen.'}`
    case 'screen':
      return `The agent needs your input in the session: ${sentence(clip(card.summary.trim(), SAID))} Answer it on the screen.`
    case 'question':
      return `The agent asks: ${clip(tier.question, 200)}`
  }
}

export const ASK_AGAIN = 'Say approve or deny.'
export const LEFT = "I'll leave it on the screen."
export const APPROVED = 'Approved.'
export const DENIED = 'Denied.'
export const ANSWERED = 'Sent.'
export const CONFIRM = 'Confirm with Touch ID.'
