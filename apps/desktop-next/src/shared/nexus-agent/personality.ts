// How Nexus sounds: four presets and the controls they set, as the website has them. A
// profile keeps the tone that was picked, and each control that was moved away from it; one that matches is `null`.

export const TONES = ['calm', 'warm', 'direct', 'lively'] as const
export type Tone = (typeof TONES)[number]

export interface Personality {
  /** 0 brief to 100 detailed. */
  length: number
  /** 0 casual to 100 formal. */
  formality: number
  /** 0 none to 100 some. */
  humour: number
  emoji: boolean
  /** Shorter by text and push than in the app. */
  shortTexts: boolean
}

export const PRESETS: Record<Tone, Personality> = {
  calm: { length: 30, formality: 45, humour: 20, emoji: false, shortTexts: true },
  warm: { length: 55, formality: 35, humour: 35, emoji: false, shortTexts: true },
  direct: { length: 10, formality: 55, humour: 0, emoji: false, shortTexts: true },
  lively: { length: 45, formality: 20, humour: 70, emoji: false, shortTexts: true },
}

export const NAME_MAX = 40

/** What the person has now. `tone: 'custom'`: left to the profile's own instructions, so no preset is picked. */
export interface NexusVoice extends Personality {
  name: string
  tone: Tone | 'custom'
}

const CONTROLS = ['length', 'formality', 'humour', 'emoji', 'shortTexts'] as const

/** Each control the profile sets, else its tone's, else Calm's. */
export function voiceOf(profile: Record<string, unknown> | undefined): NexusVoice {
  const tone = profile?.tone === 'custom' ? 'custom' : (TONES.find((one) => one === profile?.tone) ?? 'calm')
  const preset = PRESETS[tone === 'custom' ? 'calm' : tone]
  const set = Object.fromEntries(CONTROLS.map((key) => [key, typeof profile?.[key] === typeof preset[key] ? profile![key] : preset[key]])) as unknown as Personality
  return { name: typeof profile?.name === 'string' && profile.name ? profile.name : 'Nexus', tone, ...set }
}

/** What Gateway keeps for `voice`. */
export function fieldsOf({ name, tone, ...set }: NexusVoice) {
  const kept = Object.fromEntries(CONTROLS.map((key) => [key, tone !== 'custom' && set[key] === PRESETS[tone][key] ? null : set[key]]))
  return { name: name.trim() || 'Nexus', tone, ...kept }
}

/** One message in this voice: the same facts and the same question in each. */
export function preview({ length, formality, humour, emoji }: Personality): string {
  const formal = formality > 66
  const funny = humour >= 50 && !formal
  const brief = length < 25
  const greeting = brief ? '' : formal ? 'Good morning.' : 'Morning.'
  const body = brief ? 'PR #482: 2 tests failed overnight.' : funny ? 'PR #482 tripped on two tests overnight.' : 'Two tests failed overnight on PR #482.'
  const more = length >= 75 ? 'The other checks passed.' : ''
  const ask = formal ? 'Shall I fix them?' : funny ? 'Want me to sort it before your coffee’s cold?' : brief ? 'Fix them?' : 'Want me to fix them?'
  return [greeting, body, more, ask].filter(Boolean).join(' ') + (emoji ? ' 🛠️' : '')
}
