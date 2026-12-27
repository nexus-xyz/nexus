import { configureSession, useSessionRow } from '@/models/sessions'
import { Gauge } from '@/features/gauge'
import { ModelChip } from './Choices'

/** The model of an open session with no project. The next message is asked with it. */
export function CloudModel({ session }: { session: string }) {
  const { model, details } = useSessionRow(session) ?? {}
  return (
    <>
      <ModelChip value={model ?? undefined} onPick={(next) => void configureSession(session, { model: next ?? '' })} />
      <Gauge agent={null} session={{ via: 'gateway', costUsd: details?.costUsd }} />
    </>
  )
}
