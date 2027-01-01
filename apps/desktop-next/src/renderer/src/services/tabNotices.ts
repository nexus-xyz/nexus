// The browser's own notifications, for a tab that is not on screen. Off until the person turns them on, which is the
// only time the browser asks. The website keeps the same choice under the same name, so it holds here too.

const KEY = 'nexus.notifications'

/** `blocked`: in the browser's settings for this site. */
export type TabNotices = 'on' | 'off' | 'blocked' | 'unsupported'

export function tabNotices(): TabNotices {
  if (typeof Notification === 'undefined') return 'unsupported'
  if (Notification.permission === 'denied') return 'blocked'
  try {
    return Notification.permission === 'granted' && localStorage.getItem(KEY) === 'on' ? 'on' : 'off'
  } catch {
    return 'off'
  }
}

/** Asks the browser first when it was never asked. Answers what holds now. */
export async function setTabNotices(on: boolean): Promise<TabNotices> {
  if (on && Notification.permission === 'default') await Notification.requestPermission()
  try {
    if (on && Notification.permission === 'granted') localStorage.setItem(KEY, 'on')
    else localStorage.removeItem(KEY)
  } catch {
    // No storage: they stay off.
  }
  return tabNotices()
}

/** Shows one. A newer one about the same thing takes its place. */
export function showTabNotice(about: string, title: string, body: string, open: () => void, silent = false) {
  if (tabNotices() !== 'on' || !document.hidden) return
  try {
    const shown = new Notification(title, { body, tag: `nexus-session-${about}`, silent })
    shown.onclick = () => {
      window.focus()
      shown.close()
      open()
    }
  } catch {
    // Chrome on Android takes them only from a service worker.
  }
}
