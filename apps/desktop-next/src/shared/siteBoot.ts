import type { Owned } from './siteAddress'

// What the website writes into the document for the app (docs/WEB.md, "The document").

/** `<script type="application/json" id="nexus-boot">`. Version 1 only adds fields. */
export interface SiteBoot {
  v: 1
  /** Names the person who is signed in to the website's relays, the same at every sign-in. It says nothing else, and
   *  opens nothing: the cookie does. The relays refuse a call that names somebody else than the cookie. */
  person: string
  /** The organization's name in the address. */
  org: string
  /** What stands before it: `''` or `/app`. */
  base: string
  /** Where Gateway's REST API answers on this origin, for this organization: `/v1/…` comes after it. */
  gateway: string
  /** Where the core protocol answers on this origin, for this organization. */
  core: string
  /** The organization's Channels on this origin. Absent: it has none here. */
  board?: string
  /** Where the person's own agent answers on this origin, for this organization: `/agent/…` comes after it. Absent: they
   *  have none here, and the app shows no Nexus. */
  agent?: string
  /** They made their account a short while ago. Nobody else gets the first run here. */
  fresh?: true
  /** Pages that stay on the website, for the app to lead to: only those this person can open now. */
  links?: readonly SiteLink[]
  signIn: string
  signOut: string
  /** The pages this app draws, below the organization. Any other address is a page of the website. */
  owns: readonly Owned[]
}

/** Says in each call whose page asks: `SiteBoot.person`. The live connection says it in its hello, with the organization. */
export const PERSON_HEADER = 'x-nexus-person'
/** The code of a 403: the page is of somebody else than the cookie. */
export const ANOTHER_PERSON = 'another_person'
/** The live connection's close code for the same. */
export const ANOTHER_PERSON_CLOSE = 4003

/** The code of a 403: the organization no longer has the app. The page leaves for the website's own. */
export const APP_OFF = 'app_off'

export interface SiteLink {
  id: string
  label: string
  /** The whole path on the website: `/app/acme/meetings`. */
  path: string
  /** Other words that find it in the palette. */
  words?: string
}
