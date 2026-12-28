import { useSyncExternalStore } from 'react'
import { CallError } from '@shared/nexus-kit/protocol/client'
import type { DraftKind } from '@shared/nexus-kit/protocol/types'
import { useStanding } from '../account'
import { core } from '@/services/core'
import { ask, inSession } from '../change'
import { offers, serverOf } from './server'

// A name for git, and words that a model writes from the changes (`gitSetup`).

/** Git knows no name for a commit, so it made none. */
export const wantsName = (error: unknown) => error instanceof CallError && error.error?.nexus?.reason === 'noIdentity'

/** Saves the name for every repository on the session's computer that has none of its own. */
export const saveName = (session: string, name: string, email: string) => ask(serverOf(session), 'setGitIdentity', { name: name.trim(), email: email.trim() })

const onStatus = (changed: () => void) => {
  const ends = [core('local').statusChanges(changed), core('cloud').statusChanges(changed)]
  return () => ends.forEach((end) => end())
}
/** The model runs on the organization's credits, so it needs an account, and never runs unless the person asks. */
export function useCanDraft(session: string) {
  const offered = useSyncExternalStore(onStatus, () => offers(session, 'gitSetup'))
  return useStanding() !== 'none' && offered
}
export const draft = (session: string, kind: DraftKind, repo?: string) => inSession(session, 'draftSessionText', { kind, repo })
