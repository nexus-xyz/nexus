import type { NewBot } from '@shared/rest/bots'
import type { PaysFor } from './pays'

// The New bot form in plain words. A port of crates/nexus-desktop-pages/src/bot_new/choices.rs and of
// nexus-desktop-models' `NewBotError`.

export type Field = 'name' | 'job' | 'owner'
export interface Fix {
  field: Field
  words: string
}

/** What to fix first. `names`: the bots that the person sees already. */
export function draftFix({ name, job, owner, pays }: NewBot, names: readonly string[]): Fix | undefined {
  const same = name.trim().toLowerCase()
  if (!same) return { field: 'name', words: 'Give the bot a name.' }
  if (names.some((one) => one.trim().toLowerCase() === same)) return { field: 'name', words: 'You have a bot with this name. Pick another.' }
  if (!job.trim()) return { field: 'job', words: "Write instructions for the bot." }
  if (owner === 'company' && pays === 'plan') return { field: 'owner', words: "A company bot can't use a personal plan." }
}

export function worksIn(names: readonly string[]): string {
  const [first, second] = names
  if (!first) return 'Pick projects'
  return names.length > 2 ? `${first} and ${names.length - 1} more` : second ? `${first} and ${second}` : first
}

/** Whom the bot acts as, who pays, and how its work is signed. */
export function ownerHelp({ org, admin, company, name, person, pays }: { org: string; admin: boolean; company: boolean; name: string; person: string; pays: PaysFor | undefined }): string {
  if (company) return `Billed to ${org}'s budget. Works on GitHub as the Nexus app, and starts with an empty memory.`
  const first = person.trim().split(/\s+/)[0]
  return [
    pays ? `Acts as you. Billed to ${pays.payer === 'plan' ? 'your plan' : `the ${pays.budget}`}.` : 'Acts as you.',
    name.trim() && first ? `Its work is signed “${name.trim()}, for ${first}”.` : '',
    admin || !org ? '' : `Only ${org} admins can make company bots.`,
  ]
    .filter(Boolean)
    .join(' ')
}
