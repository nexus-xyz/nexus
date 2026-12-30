import { forget, keysUnder, readJson, writeJson } from './persist'
import { dropFilesOf } from './platform/draftFiles'
import { dropPlan } from './platform/planStore'
import { dropPdfNotes } from './platform/pdfNotes'

// A person who signs out on the website may leave a computer that is not theirs. What this browser kept of them goes:
// their Claude sign-in, their unsent words and files, in every organization, their notes in PDFs, and what names their work. The look, the shortcuts and the
// microphone belong to the browser and stay, as does what the website itself keeps here, and another person's words.

/** Not of one person by name, and about their work: a project's id, the last view. */
const TRACES = ['lastRoute', 'home.project', 'shown-project', 'shownSession', 'sidebar.folds', 'notices-dismissed', 'handoff', 'pinned-models']

/** Whose a scope of models/account.ts is: `["https://nexus.inc","u_sam","org_acme"]`. */
function userOf(scope: string): string | undefined {
  try {
    const named: unknown = JSON.parse(scope)
    return Array.isArray(named) && typeof named[1] === 'string' ? named[1] : undefined
  } catch {
    return undefined
  }
}

/** What the website calls each person who used the app in this browser, and their id at Gateway, which names what it kept. */
const NAMES = 'person/'
const named = (person: string) => readJson<string | undefined>(NAMES + person, undefined)

/** So that a sign-out on a page of the website, which knows only its own name for them, finds what is theirs. */
export function rememberName(person: string, user: string) {
  if (named(person) !== user) writeJson(NAMES + person, user)
}

/** Nobody by this name used the app here: then nothing is theirs, and the traces are of somebody else. */
export async function forgetByName(person: string): Promise<void> {
  const user = named(person)
  if (user) await forgetPerson(user)
}

/** `user`: the person's id at Gateway. Undefined: this page never learned it, so only the traces go. */
export async function forgetPerson(user: string | undefined): Promise<void> {
  for (const key of TRACES) forget(key)
  for (const key of keysUnder('detach.')) forget(`detach.${key}`)
  // `out`: nobody. What was in a box while the page closed could have got there.
  const theirs = (scope: string) => scope === 'out' || (user !== undefined && userOf(scope) === user)
  for (const key of keysUnder('kept/')) if (theirs(decodeURIComponent(key.split('/')[0]!))) forget(`kept/${key}`)
  for (const key of keysUnder('board-unread|')) if (theirs(key)) forget(`board-unread|${key}`)
  // Which conversation with Nexus they were in (platform/nexusPage.ts).
  // And what they asked it that has no answer yet (platform/nexusBook.ts).
  if (user) for (const kind of ['nexus-conversation|', 'nexus-asked|']) for (const key of keysUnder(`${kind}${user}|`)) forget(`${kind}${user}|${key}`)
  if (readJson<string[]>('last-person', [])[1] === user) forget('last-person')
  if (user) for (const person of keysUnder(NAMES)) if (named(person) === user) forget(NAMES + person)
  // Their Claude sign-in goes first: it is worth more than all the rest.
  if (user) await dropPlan(user).catch(() => {})
  // The notes in their PDFs and where they read.
  if (user) {
    for (const key of ['pdf-reading|', 'pdf-imports|']) forget(key + user)
    await dropPdfNotes(user)
  }
  await dropFilesOf(theirs)
}
