import { Suspense } from 'react'
import { useMachine } from '@/features/cloud-machines'
import { part } from '@/models/registry'
import { useServerOf, useSessionRow } from '@/models/sessions'
import { platform } from '@/services/platform'
import { useActiveSecrets } from './useActiveSecrets'

/** Few sessions hold a secret, so the button and its list are not in what each session loads. */
const HeldSecrets = part(() => import('./HeldSecrets').then((m) => m.HeldSecrets))

/** In a session's top bar, only while an agent of it holds a secret file. */
export function ActiveSecretsButton({ session }: { session: string }) {
  const row = useSessionRow(session)
  const server = useServerOf(session)
  if (!platform().has.localEngine || !row || row.kind === 'chat' || !server || server === 'nexus') return null
  return <Holding key={session} session={session} cloud={server === 'cloud'} />
}

function Holding({ session, cloud }: { session: string; cloud: boolean }) {
  const machine = useMachine(session)
  const { held, gone } = useActiveSecrets(session, cloud, !cloud || (machine?.state === 'ready' && machine.online !== false))
  if (!held.length) return null
  return (
    <Suspense>
      <HeldSecrets session={session} cloud={cloud} held={held} gone={gone} />
    </Suspense>
  )
}
