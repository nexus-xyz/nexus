import type { NexusLink, PromptLink } from '@shared/links'
import { MAX_WAITING } from '@shared/links'
import { useChosen } from '@/features/home'
import { goesWithout, useAccount } from '@/models/account'
import { readDraft, writeDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { useLists } from '@/models/sessions'
import { match } from './match'
import { useLinkNotes } from './notes'

// Opens `nexus://` links (src/shared/links.ts reads them). A link only fills in a draft or opens a view: any page can
// make one, so it never sends, adds or changes anything by itself.

let waiting: NexusLink[] = []
const signedIn = () => useAccount.getState().auth.status === 'signed-in'

function open(link: NexusLink) {
  if (link.kind === 'refused') return notify("This link doesn't open", { tone: 'error', description: link.reason })
  if (link.kind === 'open') return
  const { auth } = useAccount.getState()
  if (!signedIn() && !(goesWithout() && link.kind !== 'install')) {
    if (waiting.length < MAX_WAITING) waiting.push(link)
    if (auth.status === 'signed-out') notify('Sign in to Nexus to open this link.')
    return
  }
  if (link.kind === 'agents') return navigate('settings', { section: 'agents' })
  if (link.kind === 'install') return openOverlay('install', { handle: link.handle, item: link.item, referrer: link.referrer })
  const before = readDraft('home').trim()
  if (!before || !link.prompt || before === link.prompt) return fill(link)
  // The person's own words are not a link's to throw away.
  // Not `confirm` of the settings: that brings all their parts into the first load.
  openOverlay('confirm', {
    ask: {
      title: 'Replace your draft?',
      body: `You have an unsent message: “${before.length > 120 ? `${before.slice(0, 120).trimEnd()}…` : before}”. The link would replace it.`,
      action: 'Use the link',
      run: () => Promise.resolve(fill(link)),
    },
  })
}

function fill({ prompt, repo, agent, model, notes }: PromptLink) {
  const found = repo ? match(repo, useLists.getState().projects) : undefined
  const more = found?.note ? [found.note] : []
  navigate('home', found?.project ? { project: found.project } : {})
  if (prompt) writeDraft('home', prompt)
  // After the home screen is there, so they count for the project that it opens on.
  setTimeout(() => {
    useChosen.setState({ ...(agent && { agent }), ...(model && { model }) }, true)
    useLinkNotes.setState({ notes: [...notes, ...more], missing: found?.missing && repo ? repo : undefined })
  })
}

/** The link's project is found in the lists, so they come first. They may never come: then it opens without. */
function whenListed(run: () => void) {
  const there = () => Object.values(useLists.getState().loaded).some(Boolean)
  if (there()) return run()
  const go = () => {
    clearTimeout(timer)
    stop()
    run()
  }
  const timer = setTimeout(go, 3_000)
  const stop = useLists.subscribe(() => there() && go())
}

export const openLink = (link: NexusLink) => (link.kind === 'new' && link.repo ? whenListed(() => open(link)) : open(link))

useAccount.subscribe(({ auth }, { auth: before }) => {
  if (auth.status !== 'signed-in' || before.status === 'signed-in' || waiting.length === 0) return
  const links = waiting
  waiting = []
  // The sign-in empties what the person before had open, drafts too, and it does so after it told us.
  queueMicrotask(() => whenListed(() => links.forEach(open)))
})
