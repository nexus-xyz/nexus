import type { PlanSession } from '@shared/rest/planDevices'
import { CONFIRM_DEVICE } from '@shared/planLogins'
import { useAllowDevice } from '@/models/allowDevice'
import { Button, Checkbox } from '@/ui'

export const sessionsCount = (count: number) => (count === 1 ? '1 session' : `${count} sessions`)

/** The person's open cloud sessions on a plan, and whether they stop too. For a dialog that ends a device or a sign-in. */
export function StopSessions({ sessions, stops, onChange }: { sessions: readonly PlanSession[]; stops: boolean; onChange(stops: boolean): void }) {
  const label = sessions.length === 1 ? 'Stop this session too' : 'Stop these sessions too'
  return (
    <>
      <ul className="flex max-h-40 list-disc flex-col gap-0.5 overflow-y-auto pl-5 text-sm break-words text-secondary">
        {sessions.map((one) => (
          <li key={one.id}>{one.title ?? 'Untitled session'}</li>
        ))}
      </ul>
      <label className="flex items-center gap-2 text-sm text-foreground">
        <Checkbox checked={stops} onCheckedChange={onChange} label={label} />
        {label}
      </label>
    </>
  )
}

export interface Refusal {
  words: string
  code?: string
}
export const refusalIn = (error: unknown): Refusal => ({ words: (error as Error).message, code: (error as { code?: string }).code })
/** Why it did not happen. A device that is not allowed gets the way to the page where its person allows it. */
export function StopRefused({ why }: { why: Refusal | undefined }) {
  const allow = useAllowDevice()
  if (!why) return null
  if (why.code !== CONFIRM_DEVICE)
    return (
      <p role="alert" className="text-sm text-destructive">
        {why.words}
      </p>
    )
  return (
    <div className="flex items-center gap-2">
      <p role="alert" className="min-w-0 flex-1 text-sm text-foreground">
        Allow this device in Nexus on the web first, then try again here.
      </p>
      {allow && (
        <Button size="sm" onClick={allow}>
          Open Nexus
        </Button>
      )}
    </div>
  )
}
