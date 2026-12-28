// What the person asks of the call itself, not of the agent. Only a short, whole phrase counts: "continue with the
// refactor" is an instruction and goes to the agent. A port of crates/nexus-desktop-voice/src/asides.rs.

export type Aside = 'more' | 'status'

const MORE = new Set(['more', 'say more', 'tell me more', 'continue', 'go on', 'keep going', 'read the rest', 'read me the rest', 'what else'])
const STATUS = new Set(['status', 'status update', 'whats the status', 'what are you doing', 'what are you working on', 'whats happening', 'what is happening', 'where are you', 'where are you at', 'hows it going', 'how is it going', 'progress'])
/** Words the person may add around a phrase. */
const FILLERS = new Set(['nexus', 'ok', 'okay', 'please', 'so', 'and', 'hey', 'now'])

export function aside(words: string): Aside | undefined {
  const parts = words.replace(/['’]/g, '').toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean)
  while (FILLERS.has(parts[0] ?? '')) parts.shift()
  while (FILLERS.has(parts.at(-1) ?? '')) parts.pop()
  const phrase = parts.join(' ')
  return MORE.has(phrase) ? 'more' : STATUS.has(phrase) ? 'status' : undefined
}
