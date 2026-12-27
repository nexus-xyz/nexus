import type { Install } from '@shared/rest/catalog'

// What adding a setup would do against what Nexus has, as GPUI plans it (crates/nexus-importers/src/catalog.rs
// `setup`): what is already there is skipped, so adding twice adds nothing.

export const MAX_INSTRUCTIONS = 64 * 1024

export interface Step {
  name: string
  kind: 'skill' | 'rule'
  /** Why it is left out. Empty: it is added. */
  skip: string
}

export interface Plan {
  steps: Step[]
  skills: { name: string; content: string }[]
  /** The instructions' whole new text. Null: nothing to write. */
  instructions: string | null
}

const nameOf = (skill: { name: string; content: string }) => /^---\n[\s\S]*?^name:[ \t]*["']?(.+?)["']?[ \t]*$[\s\S]*?^---/m.exec(skill.content)?.[1] ?? skill.name

/** `current` is null when the account keeps no instructions, or they could not be read. */
export function planSetup(item: Install, has: { skills: string[]; instructions: string | null }): Plan {
  const skills = new Set(has.skills.map((name) => name.toLowerCase()))
  const plan: Plan = { steps: [], skills: [], instructions: null }
  for (const skill of item.skills) {
    const name = nameOf(skill)
    const adds = !skills.has(name.toLowerCase())
    skills.add(name.toLowerCase())
    plan.steps.push({ name, kind: 'skill', skip: adds ? '' : 'A skill with this name is already in Nexus' })
    if (adds) plan.skills.push({ name, content: skill.content })
  }
  let text = has.instructions
  for (const rule of item.rules) {
    const [name, body] = [rule.name.trim(), rule.content.trim()]
    if (!name || !body) continue
    const skip = text === null ? "Your instructions couldn't be loaded, so this is left out" : text.includes(body) ? 'Already in your instructions' : ''
    plan.steps.push({ name, kind: 'rule', skip })
    if (skip || text === null) continue
    text = [text.trimEnd(), `## From ${item.handle}/${item.slug}: ${name}\n\n${body}\n`].filter(Boolean).join('\n\n')
    plan.instructions = text
  }
  if (plan.instructions !== null && new TextEncoder().encode(plan.instructions).length > MAX_INSTRUCTIONS) {
    plan.instructions = null
    plan.steps = plan.steps.map((s) => (s.kind === 'rule' && !s.skip ? { ...s, skip: 'Your instructions would be over 64 KiB, so this is left out' } : s))
  }
  return plan
}
