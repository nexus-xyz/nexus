import { useQuery } from '@tanstack/react-query'
import { useScopeEpoch } from '@/models/scope'
import { useNexusOffered } from '@/models/nexus'
import { call } from '@/services/platform'

/** The settings of the page "Permissions" that a link and the search find. The words hold the names GPUI had. */
export const PERMISSIONS = [
  { anchor: 'pause', label: 'Pause Nexus', words: 'stop resume turn off disable assistant agent' },
  { anchor: 'runs-on', label: 'Runs on', words: 'where nexus runs cloud my computer own machine server' },
  { anchor: 'meetings', label: 'Meetings', words: 'google meet calls join notes recording outside guests calendar' },
  { anchor: 'approvals', label: 'Approvals', words: 'what needs approval permissions ask before asks first allow confirm auto mode auto-approve tiers send email' },
  { anchor: 'spend', label: 'Purchase limit', words: 'money dollars purchase buy pay budget maximum' },
  { anchor: 'sign', label: 'Add “Sent using Nexus” to messages', words: 'signature sign email slack footer' },
  { anchor: 'learned', label: 'Always allowed', words: 'learned rules remembered approvals allow always stop asking' },
  { anchor: 'trust', label: 'People', words: 'trust levels who it may write to message contacts coworkers without asking' },
  { anchor: 'privacy', label: 'Connected accounts', words: 'privacy see read access gmail calendar slack training data disconnect' },
  { anchor: 'revoke', label: 'Revoke all access', words: 'agent links disconnect remove' },
  { anchor: 'vault', label: 'Passwords and payment methods', words: 'vault logins credentials card 1password bitwarden freeze' },
] as const

export const PERSONALITY = [
  { anchor: 'name', label: 'Name of Nexus', words: 'rename what you call it nickname' },
  { anchor: 'tone', label: 'Tone', words: 'personality voice style calm warm direct lively humor humour funny formal casual length brief detailed' },
  { anchor: 'emoji', label: 'Emoji', words: 'emojis smileys' },
  { anchor: 'texts', label: 'Shorter answers by text', words: 'telegram sms push short messages' },
] as const

export const MEMORY = [
  { anchor: 'notes', label: 'Notes', words: 'memory what nexus knows about me remembers facts forget delete clear add edit' },
  { anchor: 'learn', label: 'Learn from conversations', words: 'learning pause remember automatically turn off memory' },
  { anchor: 'summarize', label: 'Summarize long conversations', words: 'compact compaction context long automatically' },
  { anchor: 'import', label: 'Import memory', words: 'chatgpt claude gemini bring move switch from another app' },
  { anchor: 'export', label: 'Export memory', words: 'download save copy backup zip markdown' },
] as const

/** One read of the agent service. `null`: it is not there or does not offer this, so the website's page is the way. */
function useNexus<T>(name: string, read: () => Promise<T>) {
  const epoch = useScopeEpoch()
  return useQuery({ queryKey: ['nexus', name, epoch], queryFn: read, retry: false })
}
export const useMemory = () => useNexus('memory', () => call('nexus.memory'))
export const useApprovals = () => useNexus('approvals', () => call('nexus.approvals'))
export const usePrivacy = () => useNexus('privacy', () => call('nexus.privacy'))
export const useSummarizes = () => useNexus('summarizes', () => call('nexus.summarizes'))
export const useRunsOn = () => useNexus('runs-on', () => call('nexus.runsOn'))
export const useMeetings = () => useNexus('meetings', () => call('nexus.meetings'))
export const useVoice = () => useNexus('voice', () => call('nexus.voice'))
export const useWatches = () => useNexus('watches', () => call('nexus.watches'))
export const useLook = () => useNexus('look', () => call('nexus.look'))
/** What waits there waits for the person, so it looks again while the page is open. Nothing of it is kept for later. */
export function useVault() {
  const epoch = useScopeEpoch()
  return useQuery({ queryKey: ['nexus', 'vault', epoch], queryFn: () => call('nexus.vault'), retry: false, gcTime: 0, refetchInterval: ({ state }) => (state.data ? 15_000 : false) })
}

/** Beside the row in the settings' list: nothing runs, and a person should not have to look for why. */
export function usePausedSign(): string | undefined {
  const epoch = useScopeEpoch()
  const offered = useNexusOffered()
  const paused = useQuery({ queryKey: ['nexus', 'privacy', epoch], queryFn: () => call('nexus.privacy'), retry: false, enabled: offered }).data?.pause.paused
  return paused ? 'Paused' : undefined
}
