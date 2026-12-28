// What Nexus hears when a part of the app breaks, and nothing else. The body of each report:
//
//   kind        `error`, or `crash` for one that ended the app or a page
//   fatal       whether it ended something
//   name        one of NAMES, or `PageStopped`
//   message     one of our own sentences (SAID), never the error's words: those can name a file, a title or an address
//   stack       places in our build, `at index-Ab12.js:1:2345`. No names of functions, and no places outside the build
//   occurredAt, appVersion, appBuild, platform, osVersion
//
// A person's word can only get in by being on a list in this file. Gateway logs a report with the organization.
// This is the desktop app's. A browser tells less
// (clientError.ts).

export interface ErrorSeen {
  kind: 'error' | 'crash'
  fatal: boolean
  name: string
  message: string
  stack: string[]
  occurredAt: string
  /** The version that broke, when it may be another one than this. */
  version?: string
  /** A view caught it, and which view was open. For a browser's words only: no report has these. */
  caught?: boolean
  view?: string
}

const FRAMES = 32
const NAMES = ['Error', 'TypeError', 'RangeError', 'ReferenceError', 'SyntaxError', 'URIError', 'EvalError', 'AggregateError', 'AbortError', 'TimeoutError', 'NetworkError', 'NotAllowedError', 'NotFoundError', 'NotSupportedError', 'InvalidStateError', 'QuotaExceededError', 'SecurityError', 'DataCloneError', 'ChunkLoadError', 'UnknownError']
const SYSTEM = ['EACCES', 'EADDRINUSE', 'EBADF', 'EBUSY', 'ECONNREFUSED', 'ECONNRESET', 'EEXIST', 'EINVAL', 'EIO', 'EISDIR', 'EMFILE', 'ENOENT', 'ENOMEM', 'ENOSPC', 'ENOTDIR', 'ENOTEMPTY', 'ENOTFOUND', 'EPERM', 'EPIPE', 'EROFS', 'ETIMEDOUT']

/** How an engine's own message begins or ends, and what we say for it. The first that fits counts. */
const SAID: [RegExp, (found: RegExpExecArray) => string][] = [
  [/^Minified React error #(\d{1,4});/, ([, code]) => `React error ${code}`],
  [/^Cannot (read|set) properties of (undefined|null)\b/, ([, does, what]) => `Cannot ${does} properties of ${what}`],
  [/^(undefined|null) is not an object\b/, ([, what]) => `Cannot read properties of ${what}`],
  [/^can't access property .* is (undefined|null)$/, ([, what]) => `Cannot read properties of ${what}`],
  [/ is not a function$/, () => 'Not a function'],
  [/ is not a constructor$/, () => 'Not a constructor'],
  [/ is not iterable$/, () => 'Not iterable'],
  [/ is not defined$/, () => 'Not defined'],
  [/^Cannot access .* before initialization$/, () => 'Used before initialization'],
  [/^Maximum call stack size exceeded|^too much recursion/, () => 'Too much recursion'],
  [/^Invalid (array|string) length/, () => 'Invalid length'],
  [/^Converting circular structure to JSON/, () => 'Circular JSON'],
  [/dynamically imported module|^Importing a module script failed/, () => 'A part of the app did not load'],
  [/^(Failed to fetch|Load failed|NetworkError when attempting)/, () => 'Failed to fetch'],
  [/ in JSON at position | is not valid JSON$|^JSON\.parse: |^Unexpected end of JSON input/, () => 'Invalid JSON'],
]

const known = (message: string) => {
  for (const [shape, say] of SAID) {
    const found = shape.exec(message)
    if (found) return say(found)
  }
  return ''
}

function messageOf(error: Error & { code?: unknown; status?: unknown }): string {
  const { code, status, message } = error
  if (typeof code === 'string' && SYSTEM.includes(code)) return code
  if (Number.isInteger(status) && (status as number) >= 0 && (status as number) < 600) return `Status ${status as number}`
  return known(String(message).split('\n')[0]!)
}

/** `folder`: where our build is, as a stack writes it. Undefined: the line is no place in it. */
function placeOf(line: string, folder: string): string | undefined {
  const at = line.lastIndexOf(folder)
  const found = at < 0 ? null : /^[\\/]?(?:(?:assets|chunks)[\\/])?([\w-]+(?:\.[\w-]+)*\.[cm]?js):(\d{1,9}):(\d{1,9})\)?$/.exec(line.slice(at + folder.length))
  return found ? `at ${found[1]!.slice(0, 120)}:${found[2]}:${found[3]}` : undefined
}

/** A module's place is written as an address: `file:///C:/Program%20Files/…`. */
const writings = (folder: string) => [...new Set([folder, encodeURI(folder.replaceAll('\\', '/'))])]

function placesOf(error: Error, folder: string): string[] {
  let stack = String(error.stack ?? '')
  // The message comes first in it, and may have lines of its own that look like places.
  const message = String(error.message)
  const at = message ? stack.indexOf(message) : -1
  if (at >= 0) stack = stack.slice(at + message.length)
  const folders = writings(folder)
  return stack.split('\n').flatMap((line) => folders.map((one) => placeOf(line.trim(), one)).find(Boolean) ?? []).slice(0, FRAMES)
}

/** Undefined: it is not about this app. An extension of the browser throws into the same page. */
export function errorSeen(error: unknown, { folder, fatal = false, kind = 'error', now = new Date() }: { folder: string; fatal?: boolean; kind?: ErrorSeen['kind']; now?: Date }): ErrorSeen | undefined {
  if (!(error instanceof Error)) return undefined
  const stack = placesOf(error, folder)
  if (stack.length === 0) return undefined
  return { kind, fatal, name: NAMES.includes(error.name) ? error.name : 'Error', message: messageOf(error), stack, occurredAt: now.toISOString() }
}

/** One and the same error. */
export const keyOf = ({ kind, name, message, stack }: ErrorSeen) => [kind, name, message, stack[0] ?? ''].join('|')

const AGAIN = 6 * 3_600_000
const HOUR = 3_600_000
const IN_AN_HOUR = 10

/** When each error was told last, with this one. Undefined: it was told a short while ago, or many others were. */
export function tellNow(told: Readonly<Record<string, number>>, key: string, now: number): Record<string, number> | undefined {
  const lately = Object.entries(told).filter(([, at]) => at <= now && now - at < AGAIN)
  if (lately.some(([one]) => one === key) || lately.filter(([, at]) => now - at < HOUR).length >= IN_AN_HOUR) return undefined
  return { ...Object.fromEntries(lately), [key]: now }
}
