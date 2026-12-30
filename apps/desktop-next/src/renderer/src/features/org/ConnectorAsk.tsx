import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { AskAdmin, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Badge, Button, Dialog, Select, Textarea } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import type { ConnectorRequest, Connector } from '@shared/rest/connections'
import { day } from './format'

const REQUESTS = ['connections', 'requests']
export const useRequests = () => useQuery({ queryKey: REQUESTS, queryFn: () => call('connections.requests'), staleTime: 0 })
/** `All of Acme`, or the team by its name. */
export const scopeOf = (team: string | null, org: string, teams: { slug: string; name: string }[]) => (team ? (teams.find((one) => one.slug === team)?.name ?? team) : `All of ${org}`)

/** What a member reads under a connector that they asked for. */
export function asked(request: ConnectorRequest, org: string, teams: { slug: string; name: string }[]) {
  return `You asked ${day(request.requestedAt)}, for ${scopeOf(request.team, org, teams)}. An owner or admin decides, and you'll get the answer in your inbox.`
}

/** A member's way to ask for a connector that is off for them. A server with no requests: the question to send, copied. */
export function ConnectorAsk({ connector }: { connector: Connector }) {
  const requests = useRequests()
  const [open, setOpen] = useState(false)
  if (requests.isError && !requests.data) return <AskAdmin message={`Could you turn on ${connector.name} for me in Nexus?`} />
  if (!requests.data) return null
  if (requests.data.some((one) => one.connector === connector.id && one.state === 'held')) return <Badge>Asked</Badge>
  return (
    <>
      <Button size="sm" aria-label={`Ask an admin for ${connector.name}`} onClick={() => setOpen(true)}>
        Ask an admin
      </Button>
      {open && <AskForm connector={connector} close={() => setOpen(false)} />}
    </>
  )
}

function AskForm({ connector, close }: { connector: Connector; close(): void }) {
  const access = useAccess()
  const client = useQueryClient()
  const { save, busy, error } = useSave(REQUESTS)
  // A short name is never empty, so this one stands for everybody.
  const [team, setTeam] = useState(' ')
  const [note, setNote] = useState('')
  const send = async () => {
    if (await save(() => call('connections.ask', { connector: connector.id, team: team.trim() || undefined, note: note.trim() || undefined }))) {
      void client.invalidateQueries({ queryKey: ['connections'] })
      close()
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(now) => !now && close()}
      title={`Ask to use ${connector.name}`}
      mark={<ServiceGlyph id={connector.id} name={connector.name} drawn={connector.drawn} />}
      description="Owners and admins decide. You'll get the answer in your inbox."
      cancel="Cancel"
      footer={
        <Button variant="primary" loading={busy} disabled={busy} onClick={() => void send()}>
          Send request
        </Button>
      }
    >
      {access.teams.length > 0 && (
        <div className="flex items-center justify-between gap-3 text-sm">
          For
          <Select label="Who it is for" value={team} onValueChange={setTeam} options={[{ value: ' ', label: `All of ${access.orgName}` }, ...access.teams.map((one) => ({ value: one.slug, label: one.name }))]} />
        </div>
      )}
      <Textarea aria-label="Why" placeholder="Optional: what you need it for" maxLength={500} rows={3} value={note} onChange={(e) => setNote(e.target.value)} />
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </Dialog>
  )
}
