import type { DragEvent } from 'react'
import type { SidebarGroup } from '@shared/view-models'
import { scopedStore } from '@/models/scope'
import { useLists } from '@/models/sessions'
import { useSelect } from './select'

// What is dragged in the sidebar: a section or project by its key, or a session by its id, and where it would land.

interface Drag {
  kind?: 'group' | 'session'
  id?: string
  /** The session's group, by key. */
  from?: string
  over?: { id: string; where: 'before' | 'after' | 'into' }
}

export const useDrag = scopedStore<Drag>(() => ({}))
export const endDrag = () => useDrag.setState({ kind: undefined, id: undefined, from: undefined, over: undefined }, true)

export function startDrag(event: DragEvent, drag: { kind: 'group' | 'session'; id: string; from?: string }) {
  event.stopPropagation()
  event.dataTransfer.effectAllowed = 'move'
  event.dataTransfer.setData('text/plain', drag.id)
  useDrag.setState(drag)
}

/**
 * The handlers of something that takes a drop. `takes` says where the dragged thing would land on `id`, or nowhere.
 * `after` is true with the pointer on the lower half.
 */
export function dropTarget(id: string, takes: (drag: Drag, after: boolean) => 'before' | 'after' | 'into' | undefined, drop: (drag: Drag, after: boolean) => void) {
  const lower = (event: DragEvent) => {
    const { top, height } = event.currentTarget.getBoundingClientRect()
    return event.clientY > top + height / 2
  }
  return {
    onDragOver(event: DragEvent) {
      const where = takes(useDrag.getState(), lower(event))
      if (!where) return
      event.preventDefault()
      event.stopPropagation()
      const { over } = useDrag.getState()
      if (over?.id !== id || over.where !== where) useDrag.setState({ over: { id, where } })
    },
    onDragLeave(event: DragEvent) {
      if (!event.currentTarget.contains(event.relatedTarget as Node) && useDrag.getState().over?.id === id) useDrag.setState({ over: undefined })
    },
    onDrop(event: DragEvent) {
      event.preventDefault()
      event.stopPropagation()
      drop(useDrag.getState(), lower(event))
      endDrag()
    },
  }
}

/** A session dragged from another group can go into this one: any section takes it, a project only its own sessions. */
export function takesSession(group: Pick<SidebarGroup, 'kind' | 'id'>, session: string): boolean {
  if (group.kind === 'section') return true
  const { sessions, joined } = useLists.getState()
  const project = sessions.get(session)?.row.project
  return !!project && (joined.aliases.get(project) ?? project) === group.id
}

/** The sessions a drag moves: the picked ones when the dragged one is among them. */
export const draggedSessions = (drag: Drag): string[] => {
  const { ids } = useSelect.getState()
  return ids.has(drag.id!) ? [...ids] : [drag.id!]
}

/** Where the drop on `id` would land, for its line or fill. */
export const useDropMark = (id: string) => useDrag((drag) => (drag.over?.id === id ? drag.over.where : undefined))
