// The numbers of releases, in one place. `version` in package.json is the release that is worked on, and a beta of it
// adds its count: 0.1.0-beta.1, 0.1.0-beta.2. The tags say which are taken. Today's app counts apart, in feeds of its own.
const SHAPE = /^(\d+)\.(\d+)\.(\d+)(?:-beta\.(\d+))?$/

export function parts(version) {
  const found = SHAPE.exec(version)
  if (!found) throw new Error(`${version} is no version such as 0.1.0-beta.2`)
  // A release comes after its betas.
  return [1, 2, 3, 4].map((at) => (found[at] === undefined ? Infinity : Number(found[at])))
}
export function newer(one, other) {
  const [a, b] = [parts(one), parts(other)]
  const at = a.findIndex((part, i) => part !== b[i])
  return at >= 0 && a[at] > b[at]
}

/** The version of the next beta. `asked`: a person's own choice, which must come after everything that is out. */
export function nextBeta(base, tags, asked = '') {
  if (!/^\d+\.\d+\.\d+$/.test(base)) throw new Error(`package.json has the version ${base}. A release needs x.y.z there.`)
  const out = tags.map((tag) => tag.replace(/^v/, '')).filter((version) => SHAPE.test(version))
  const last = Math.max(0, ...out.filter((version) => version.startsWith(`${base}-beta.`)).map((version) => parts(version)[3]))
  const next = asked || `${base}-beta.${last + 1}`
  if (!/-beta\.[1-9]\d*$/.test(next) || !SHAPE.test(next)) throw new Error(`${next} is no beta such as ${base}-beta.${last + 1}`)
  const later = out.find((version) => !newer(next, version))
  if (later) throw new Error(`${later} is out already, and ${next} doesn't come after it. No app would take it. Raise the version in package.json.`)
  return next
}

/** The version itself, once its betas are done. */
export function nextStable(base, tags) {
  if (!/^\d+\.\d+\.\d+$/.test(base)) throw new Error(`package.json has the version ${base}. A release needs x.y.z there.`)
  const later = tags.filter((version) => SHAPE.test(version)).find((version) => !newer(base, version))
  if (later) throw new Error(`${later} is out already, and ${base} doesn't come after it. No app would take it. Raise the version in package.json.`)
  return base
}
