import { useSyncExternalStore } from 'react'

const media = () => matchMedia('(prefers-color-scheme: dark)')
function watch(changed: () => void) {
  const pinned = new MutationObserver(changed)
  pinned.observe(document.documentElement, { attributeFilter: ['data-theme'] })
  const system = media()
  system.addEventListener('change', changed)
  return () => (pinned.disconnect(), system.removeEventListener('change', changed))
}
/** What `data-theme` pins, else the system. For what is drawn into a picture, which has no colours of its own to change. */
export const useDark = () => useSyncExternalStore(watch, () => (document.documentElement.dataset.theme ?? (media().matches ? 'dark' : 'light')) === 'dark')
