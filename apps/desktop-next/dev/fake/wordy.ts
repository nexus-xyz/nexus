// `?world=wordy`: every name a person or an organization can choose is as long as it gets, to see that each page holds.

const LONG = 'of the Internationalisation and Developer Experience Working Group'
const NAMED = new Set(['name', 'displayName', 'label', 'title', 'identity'])

export function wordy(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(wordy)
  if (!value || typeof value !== 'object') return value
  const shown = 'displayName' in value
  return Object.fromEntries(
    Object.entries(value).map(([key, one]) => {
      if (typeof one !== 'string' || !one) return [key, wordy(one)]
      if (key === 'email') return [key, `averyveryverylongfirstname.andanevenlongerfamilyname+${one}`]
      // A connector's `name` is its id; a team's or a skill's slug is not a `name`.
      return [key, NAMED.has(key) && !(key === 'name' && shown) ? `${one} ${LONG}` : one]
    }),
  )
}
