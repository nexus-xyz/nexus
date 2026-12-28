// What this app is called. Only `folder` is the same everywhere: the app beside today's and the one that takes its place
// have one home, and so one engine, one list of sessions, and one of the two open at a time.

export interface Names {
  /** What a person reads: the menus, About, a notification, the browsers' list of sign-ins. */
  shown: string
  /** The folder of its settings. */
  folder: string
  /**
   * On a Mac, Chromium names the app's one item in the Keychain after this ("… Safe Storage"). The system gives an item
   * only to the app that made it, by its id and its maker, and asks for a password for every other. So each kind of
   * build has an item of its own.
   */
  key: string
}

export function namesOf({ signed, replaces }: { signed: boolean; replaces: boolean }): Names {
  const folder = 'Nexus Electron'
  if (!replaces) return { shown: folder, folder, key: signed ? `${folder} Release` : folder }
  // Not "Nexus": an older app of ours may have an item with that name.
  return { shown: 'Nexus', folder, key: signed ? 'Nexus Desktop' : 'Nexus Desktop Trial' }
}
