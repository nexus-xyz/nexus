/** Why a new bot can't have this name. `names`: the bots that the person sees already. */
export function nameFix(name: string, names: readonly string[]): string | undefined {
  const same = name.trim().toLowerCase()
  if (!same) return 'Give the bot a name.'
  if (names.some((one) => one.trim().toLowerCase() === same)) return 'You have a bot with this name. Pick another.'
}

export function worksIn(names: readonly string[]): string {
  const [first, second] = names
  if (!first) return 'Pick projects'
  return names.length > 2 ? `${first} and ${names.length - 1} more` : second ? `${first} and ${second}` : first
}
