import { useEffect } from 'react'
import { onTyped, readDraft } from '@/models/drafts'
import { type For, typesFor } from '@/models/sessions/readyMachine'

/** Fewer letters can be a slip. */
const ENOUGH = 3
/** A choice that goes by, as in a list, asks for nothing. */
const SETTLES = 400

let typed = false

/** Starts the machine of a new cloud session while its first message is typed. Undefined: this session gets none ahead. */
export function useReadyMachine(what: For | undefined) {
  const project = what?.project
  const onPlan = what?.onPlan
  useEffect(() => {
    if (onPlan === undefined) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const ask = () => (timer ??= setTimeout(() => ((timer = undefined), typed && typesFor({ project, onPlan })), SETTLES))
    const off = onTyped('home', (text) => {
      typed = text.trim().length >= ENOUGH
      if (typed) ask()
    })
    // They typed, and then changed the project or who pays.
    if (typed && readDraft('home').trim()) ask()
    return () => (off(), clearTimeout(timer))
  }, [project, onPlan])
}
