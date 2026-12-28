import { scopedStore } from '@/models/scope'

/** The session whose title is a field now. */
export const useRenaming = scopedStore<string | null>(() => null)
