import { scopedStore } from '@/models/scope'

/** Where the runs change model in a chat: under the run that was the newest then. For as long as the app runs, as in the desktop app. */
export const useModelMarks = scopedStore<Record<string, { after: string; words: string } | undefined>>(() => ({}))
