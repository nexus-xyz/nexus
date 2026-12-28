import { configureSession, useSessionRow } from '@/models/sessions'
import { ModelChip } from './Choices'

/** The model of an open session with no project. The next message is asked with it. */
export function CloudModel({ session }: { session: string }) {
  return <ModelChip value={useSessionRow(session)?.model ?? undefined} onPick={(next) => void configureSession(session, { model: next ?? '' })} />
}
