import { useEffect, useState, useSyncExternalStore } from 'react'
import type { Prompt } from '@/models/sessions'
import { inRow } from './prompts'

// The requests that a row of the transcript asks itself, where the person can see all of it. Each other one has its card
// over the composer, so a request is always in view, and never twice.

let rows: ReadonlySet<string> = new Set()
const changed = new Set<() => void>()
const now = (next: ReadonlySet<string>) => {
  rows = next
  changed.forEach((tell) => tell())
}

/** A row asks it from now on. Answers what gives it back to the composer. */
export function askInRow(request: string) {
  now(new Set([...rows, request]))
  return () => now(new Set([...rows].filter((one) => one !== request)))
}

const useInRow = () =>
  useSyncExternalStore(
    (tell) => (changed.add(tell), () => void changed.delete(tell)),
    () => rows,
  )

/** How long a new request waits for its row, in ms, before the composer asks it: the card must not show and go again. */
const COMES = 300

/** The requests that the composer asks: all but those in a row, and those whose row may still come. */
export function useOverComposer(all: readonly Prompt[]): Prompt[] {
  const rows = useInRow()
  const ids = all.map((one) => one.requestId).join('\n')
  const [waited, setWaited] = useState('')
  useEffect(() => {
    const timer = setTimeout(() => setWaited(ids), COMES)
    return () => clearTimeout(timer)
  }, [ids])
  const over = waited.split('\n')
  return all.filter((one) => !rows.has(one.requestId) && (!inRow(one) || over.includes(one.requestId)))
}
