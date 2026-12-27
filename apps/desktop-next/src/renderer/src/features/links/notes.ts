import { scopedStore } from '@/models/scope'

/** What the link on the home screen wanted that could not be had. Null: no link is there. */
export const useLinkNotes = scopedStore<{ notes: string[] | null; /** Its repository, that no project has. */ missing?: string }>(() => ({ notes: null }), { early: true })

export const closeNotes = () => useLinkNotes.setState({ notes: null, missing: undefined })
