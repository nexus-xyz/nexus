import { useContext } from 'react'
import { Bare } from './FindBar'

/** The words around the current match, under a result that has no place to mark it. */
export function Excerpt({ cell, output }: { cell: number; output: number }) {
  const hit = useContext(Bare)
  if (hit?.cell !== cell || hit.output !== output) return null
  return <pre data-excerpt="find" className="selectable whitespace-pre-wrap break-words font-mono text-sm">{hit.excerpt}</pre>
}
