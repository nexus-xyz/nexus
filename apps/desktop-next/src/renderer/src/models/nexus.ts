import { useSyncExternalStore } from 'react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { core } from '@/services/core'
import { call, platform } from '@/services/platform'
import { queryClient } from '@/services/query'
import { useSignedIn } from './account'
import { failed } from './notices'
import { useScopeEpoch } from './scope'

// Nexus, the person's own agent: whether it is there to talk to. Its conversations are sessions of a server of their
// own (`nexus`, see src/shared/nexus-agent), and this is where the rest of the app asks about it.

const up = () => platform().has.nexus && core('nexus').status().kind === 'up'
const listen = (changed: () => void) => (platform().has.nexus ? core('nexus').statusChanges(changed) : () => {})

/** Somebody is signed in, and their Nexus has the agent. */
export function useNexusOffered(): boolean {
  const signedIn = useSignedIn() !== null
  return useSyncExternalStore(listen, up) && signedIn
}
export const nexusOffered = up

const modelKey = (epoch: unknown) => ['nexus', 'model', epoch]
/** The models that may answer, and the one kept for this person. `null`: there is nothing to choose. */
export function useNexusModels() {
  const epoch = useScopeEpoch()
  const offered = useNexusOffered()
  return useQuery({ queryKey: modelKey(epoch), enabled: offered, staleTime: 60_000, retry: false, queryFn: () => call('nexus.model') }).data
}

/** Keeps another model, for all sessions with Nexus: the service knows no model of one session. */
export function usePickNexusModel() {
  const epoch = useScopeEpoch()
  return useMutation({
    mutationFn: (model: string) => call('nexus.setModel', { model }),
    onSuccess: (now) => queryClient.setQueryData(modelKey(epoch), now),
    onError: failed("Couldn't change the model"),
  })
}
