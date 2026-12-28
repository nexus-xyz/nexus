import { useEffect } from 'react'

/**
 * The browser's tab, or the window: the thing's own name first. The kind of view says it until then (app/Views.tsx),
 * whose title goes in before this one. Never words that a person has not sent.
 */
export function useTitle(name: string | undefined) {
  useEffect(() => {
    if (name) document.title = `${name} · Nexus`
  }, [name])
}
