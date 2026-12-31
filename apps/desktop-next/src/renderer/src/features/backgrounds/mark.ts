import { useLayoutEffect } from 'react'

/** What lies on the art says so: see `in-data-art` in the chips and the rows. */
export function useArtMark(name: string | undefined) {
  useLayoutEffect(() => {
    if (!name) return
    const root = document.documentElement
    root.dataset.art = name
    return () => void delete root.dataset.art
  }, [name])
}
