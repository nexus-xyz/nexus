// The tabs of one browser tell each other who is signed in (docs/WEB.md, "Whose tab it is"). It is only faster: the
// website refuses a call for anybody but the person its cookie names, and a tab that hears nothing learns it there.

/** `out`: the person signed out. Without `person` it comes from a page of the website: whoever it was. */
export interface Said {
  person?: string
  out?: true
}

interface Hears {
  /** Somebody else is signed in now. */
  another(): void
  /** The person signed out in another tab. */
  out(): void
  /** The same person is signed in, in a new page. */
  back(): void
}

const NAME = 'nexus.person'

/** Says who this page is for, and hears the others. The answer says something to all of them. */
export function siteTabs(person: string, hears: Hears): (said: Said) => void {
  // A browser without it still has the website's refusal.
  if (typeof BroadcastChannel === 'undefined') return () => {}
  const channel = new BroadcastChannel(NAME)
  channel.onmessage = ({ data }: MessageEvent<Said>) => {
    if (data.out) return void ((data.person ?? person) === person && hears.out())
    if (data.person === person) hears.back()
    else if (data.person) hears.another()
  }
  const say = (said: Said) => channel.postMessage(said)
  say({ person })
  return say
}
