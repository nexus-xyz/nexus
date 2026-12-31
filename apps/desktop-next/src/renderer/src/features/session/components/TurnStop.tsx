import { useRef } from 'react'
import { openPicker } from '@/features/model-picker'
import { canPass, coveredOf, type Stop, StopLine } from '@/features/pay'
import { configureSession, useSessionRow } from '@/models/sessions'
import { now } from '@/services/core'
import { useChoices } from './SessionPickers'

/** What stopped the last turn, and what goes on from here. `retry` sends its message again. */
export function TurnStop({ session, stop, retry, startNew }: { session: string; stop: Stop; retry?(): Promise<void>; startNew(): void }) {
  const model = useSessionRow(session)?.model
  const { data, isLoading } = useChoices(session)
  const going = useRef(false)
  const passes = canPass(stop, model, now())
  /** The model changes first, so the message goes to it. A second press meanwhile sends nothing. */
  const goOnWith = async (value: string) => {
    if (going.current) return
    going.current = true
    if (await configureSession(session, { model: value })) await retry?.()
    going.current = false
  }
  const covered = stop.covered && !passes && retry ? coveredOf(stop, data?.model.map(({ value }) => value) ?? []) : []
  const pick = stop.smaller || (stop.covered && !passes && !isLoading && !covered.length)
  return <StopLine stop={stop} onRetry={passes && retry ? () => void retry() : undefined} uses={covered.map(({ value, name }) => ({ name, go: () => void goOnWith(value) }))} onPickModel={pick ? () => openPicker(true) : undefined} onStartNew={startNew} />
}
