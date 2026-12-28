/** Takes "Opus" and [5, 6] from "Claude Opus 5.6". Undefined: its name has no version. */
function familyOf(maker: string, name: string) {
  const version = /\d+(?:\.\d+)*/.exec(name)?.[0]
  return version === undefined ? undefined : { family: `${maker} ${name.replace(version, '')}`, version: version.split('.').map(Number) }
}
const newer = (a: number[], b: number[]) => {
  for (let at = 0; at < Math.max(a.length, b.length); at++) if ((a[at] ?? 0) !== (b[at] ?? 0)) return (a[at] ?? 0) > (b[at] ?? 0)
  return false
}

/** The models of which the list has a newer one, by their keys. Never `keep`. */
export function older(models: readonly { key: string; maker: string; name: string }[], keep?: string): Set<string> {
  const all = models.map(({ key, maker, name }) => ({ key, of: familyOf(maker, name) }))
  return new Set(all.filter(({ key, of }) => of && key !== keep && all.some((one) => one.of?.family === of.family && newer(one.of.version, of.version))).map(({ key }) => key))
}
