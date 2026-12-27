import { scopedStore } from '@/models/scope'

// Select mode: the sessions picked for one action on all of them.

export const useSelect = scopedStore<{ on: boolean; ids: ReadonlySet<string>; anchor?: string }>(() => ({ on: false, ids: new Set() }))

export const endSelect = () => useSelect.setState({ on: false, ids: new Set(), anchor: undefined })

export function toggle(...ids: string[]) {
  useSelect.setState((now) => {
    const next = new Set(now.ids)
    const all = ids.every((id) => next.has(id))
    for (const id of ids) if (all) next.delete(id)
    else next.add(id)
    return { on: true, ids: next, anchor: ids[0] }
  })
}

/** From the last picked one to `id`, in the order on screen. */
export function selectTo(id: string, listed: readonly string[]) {
  useSelect.setState((now) => {
    const [from, to] = [listed.indexOf(now.anchor ?? id), listed.indexOf(id)]
    const range = from < 0 || to < 0 ? [id] : listed.slice(Math.min(from, to), Math.max(from, to) + 1)
    return { on: true, ids: new Set([...now.ids, ...range]), anchor: now.anchor ?? id }
  })
}

/** The sessions of the open lists, top to bottom, with those of the blocks that are out of sight (components/Rows.tsx). */
export const onScreen = (from: Element) => [...(from.closest('nav')?.querySelectorAll<HTMLElement>('[data-session], [data-away]') ?? [])].flatMap((one) => one.dataset.away?.split(' ') ?? [one.dataset.session!])
