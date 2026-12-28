import { useQuery } from '@tanstack/react-query'
import { useSyncExternalStore } from 'react'
import type { DesktopData } from '@shared/contract'
import type { EngineSettings, Feature, UpdateEngineSettingsArgs, WorktreeSettings } from '@shared/nexus-kit/protocol/types'
import { core } from '@/services/core'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { ask } from './change'

// The settings that the background service of this computer keeps and follows (the `engineSettings` feature): subsessions,
// worktrees, hooks, and whether Nexus shows conversations of other coding agents. It pushes no change of them, so they
// are read again each time a page shows them. Another window or app may have changed one.

export const KEY = ['engine-settings']

const onStatus = (changed: () => void) => core('local').statusChanges(changed)
/** Undefined: not connected yet. False: an engine from before it could. */
export const useOffered = (feature: Feature) => useSyncExternalStore(onStatus, () => core('local').hello()?.features?.includes(feature))

export const useEngineSettings = () =>
  useQuery({ queryKey: KEY, queryFn: () => ask('local', 'getEngineSettings', {}), enabled: !!useOffered('engineSettings'), staleTime: 0, refetchOnWindowFocus: 'always' })

export type Change = Omit<UpdateEngineSettingsArgs, 'idempotencyKey'>
type Folders = DesktopData['usualFolders']

/**
 * The folders as this app has them. The engine's own usual folders are the Nexus app's, which that app cleans up by its
 * own rules: where the person chose none, ours count (src/host/paths.ts).
 */
export function foldersOf(worktrees: Pick<WorktreeSettings, 'folder' | 'reviews'>, usual: Folders) {
  const one = (now: { path: string; chosen: boolean }, ours: string) => (now.chosen && now.path !== ours ? { path: now.path, chosen: true } : { path: ours, chosen: false })
  return { folder: one(worktrees.folder, usual.worktrees), reviews: one(worktrees.reviews, usual.reviews) }
}

/** What to send for `change`. Any change of the worktrees makes the engine take its folders anew, so ours go with it. */
export function withFolders(change: Change, now: Pick<WorktreeSettings, 'folder' | 'reviews'>, usual: Folders): Change {
  if (!change.worktrees) return change
  const { folder, reviews } = foldersOf(now, usual)
  return { ...change, worktrees: { ...change.worktrees, folder: change.worktrees.folder ?? folder.path, reviews: change.worktrees.reviews ?? reviews.path } }
}

export async function changeEngineSettings(change: Change) {
  let sent = change
  if (change.worktrees) {
    const [now, { usualFolders }] = await Promise.all([ask('local', 'getEngineSettings', {}), call('local.desktopData')])
    sent = withFolders(change, now.worktrees, usualFolders)
  }
  const saved: EngineSettings = await ask('local', 'updateEngineSettings', sent)
  // A read that began before the change would show the old value again.
  await queryClient.cancelQueries({ queryKey: KEY })
  queryClient.setQueryData(KEY, saved)
  void queryClient.invalidateQueries({ queryKey: ['desktop-data'] })
}
