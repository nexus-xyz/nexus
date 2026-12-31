import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Loaded, One, Row, Section, useSave } from '@/features/settings'
import { failed, notify } from '@/models/notices'
import { useScopeEpoch } from '@/models/scope'
import { call, platform } from '@/services/platform'
import { Button, Select } from '@/ui'
import { useAim } from '@/ui/aim'
import { type Login, type LoginAsk, MANAGER, type PayCard, type VaultView } from '@shared/nexus-agent/vault'
import { base64Of } from './bytes'
import { useVault } from './parts'
import { allowedText, decidedText, dollars, loginFacts, merchantFacts, stoppedText, usesCsv } from './words'

const NAME = 'Passwords and payment methods'
const at = (time: string) => new Date(time).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' })

/** The way to the page. Nothing while the service has no vault. */
export function VaultRow({ open }: { open(): void }) {
  const { data, isPending } = useVault()
  const waits = data?.asks.length
  if (data === null) return null
  return (
    <Section>
      <Row anchor="vault" label={NAME} hint={waits ? `${waits === 1 ? '1 request waits' : `${waits} requests wait`} for your answer.` : 'Nexus never sees a password or a card number.'} open={isPending ? undefined : open} />
    </Section>
  )
}

/** Which logins Nexus may use, what it asks for, and its card. No secret comes here. */
export function VaultPage({ back }: { back(): void }) {
  const query = useVault()
  const [log, setLog] = useState(false)
  if (log) return <Uses back={() => setLog(false)} />
  return (
    <One from="Permissions" back={back} title={NAME} hint="Nexus never sees a password or a card number.">
      <Loaded query={query} what="your passwords and payment methods" rows={4}>
        {(view) => (view ? <Vault view={view} openLog={() => setLog(true)} /> : <Section><Row label="No password manager or card is linked" /></Section>)}
      </Loaded>
    </One>
  )
}

function Vault({ view, openLog }: { view: VaultView; openLog(): void }) {
  return (
    <>
      {view.asks.length > 0 && (
        <Section title="Requests" hint="Nexus wants to use these logins.">
          {view.asks.map((ask, place) => (
            <Request key={ask.id} ask={ask} place={place} />
          ))}
        </Section>
      )}
      <Section title="Passwords" hint={view.manager ? `From ${MANAGER[view.manager.kind]}, ${view.manager.vault}.` : 'No password manager is linked.'}>
        {view.logins.map((login) => (
          <LoginRow key={login.id} login={login} />
        ))}
        {view.logins.length === 0 && <Row label="No logins" />}
      </Section>
      {view.card && <Payments card={view.card} view={view} />}
      <Section>
        <Row label="Activity" hint="Each time a login or the card was used." open={openLog} />
      </Section>
    </>
  )
}

/** One login, one site, one task, and until when. It starts at the least, and nothing here is chosen for the person. When it ends is
 * the service's to say, by its own clock: it refuses a late answer in words. */
function Request({ ask, place }: { ask: LoginAsk; place: number }) {
  const [length, setLength] = useState<'once' | 'until'>('once')
  const { save, busy } = useSave(['nexus', 'vault'])
  const until = length === 'until' ? ask.until : null
  const aim = useAim(`${JSON.stringify(ask)} ${place} ${length}`)
  const may = platform().has.allowLogins
  // Keep the answer visible even when the refreshed list no longer includes this request.
  const refused = (action: 'approve' | 'decline') => (error: unknown): never => {
    failed(`Couldn't ${action} the request for ${ask.name}`)(error)
    throw error
  }
  const approve = () => void save(async () => {
    const decision = await call('nexus.allowLogin', { id: ask.id, until: until !== null }).catch(refused('approve'))
    notify(decidedText(ask, decision, until))
  })
  const decline = () => void save(() => call('nexus.declineLogin', { id: ask.id }).catch(refused('decline')), `Declined. Nexus will not use ${ask.name}.`)
  return (
    <Row
      label={`Use ${ask.name} on ${ask.site}`}
      hint={[`For: ${ask.task}`, `Account: ${ask.account}, from ${MANAGER[ask.manager]}`, `Answer by ${at(ask.expiresAt)}`, ...(may ? [] : ['Approve it in the Nexus desktop app.'])].map((line) => (
        <span key={line} className="block whitespace-pre-wrap">{line}</span>
      ))}
    >
      {may && ask.until && <span className="flex phone:basis-full phone:*:flex-1"><Select label={`How long Nexus may use ${ask.name}`} disabled={busy} value={length} onValueChange={(next: 'once' | 'until') => setLength(next)} options={[{ value: 'once', label: 'Once' }, { value: 'until', label: allowedText({ kind: 'until', until: ask.until }) }]} /></span>}
      <Button size="sm" disabled={busy} aria-label={`Decline ${ask.name} on ${ask.site}`} onClick={decline}>
        Decline
      </Button>
      {may && (
        <Button size="sm" disabled={busy} aria-label={`Approve ${ask.name} on ${ask.site}`} {...aim(approve)}>
          Approve
        </Button>
      )}
    </Row>
  )
}

function LoginRow({ login }: { login: Login }) {
  const may = platform().has.allowLogins
  const { save, status, busy, error } = useSave(['nexus', 'vault'])
  return (
    <Row label={login.name} hint={loginFacts(login).join(' · ')}>
      {error && status}
      {may && login.allowed?.kind === 'until' && (
        <Button size="sm" disabled={busy} aria-label={`Ask each time for ${login.name}`} onClick={() => void save(() => call('nexus.limitLogin', { id: login.id, to: 'each' }), `Nexus asks each time for ${login.name}.`)}>
          Ask each time
        </Button>
      )}
      {may && login.allowed && (
        <Button size="sm" disabled={busy} aria-label={`Revoke ${login.name}`} onClick={() => void save(async () => notify(stoppedText(login.name, (await call('nexus.limitLogin', { id: login.id, to: 'none' })).stopped), { tone: 'success' }))}>
          Revoke
        </Button>
      )}
    </Row>
  )
}

function Payments({ card, view }: { card: PayCard; view: VaultView }) {
  const { save, status, busy, error } = useSave(['nexus', 'vault'])
  return (
    <>
      <Section title="Payment methods" foot={view.applePay && 'Apple Pay works too, with Face ID each time.'}>
        <Row label={`Nexus card ending in ${card.last4}`} hint={`${card.frozen ? 'Frozen · ' : ''}${dollars(card.spent)} of ${dollars(card.limit)} this month`}>
          {error && status}
          {card.frozen ? (
            <Button size="sm" disabled={busy} onClick={() => confirm({ title: 'Unfreeze the card?', body: `Nexus can pay with it again, up to ${dollars(card.limit)} a month. Each purchase follows your approvals.`, action: 'Unfreeze', run: () => call('nexus.freezeCard', { frozen: false }).then(() => notify('The card works again.', { tone: 'success' })) })}>
              Unfreeze
            </Button>
          ) : (
            <Button size="sm" disabled={busy} onClick={() => void save(() => call('nexus.freezeCard', { frozen: true }), 'The card is frozen. Nothing can be paid with it.')}>
              Freeze
            </Button>
          )}
        </Row>
      </Section>
      {view.merchants.length > 0 && (
        <Section title="Spending limits">
          {view.merchants.map((merchant) => (
            <Row key={merchant.id} label={merchant.name} hint={merchantFacts(merchant)} />
          ))}
        </Section>
      )}
    </>
  )
}

function Uses({ back }: { back(): void }) {
  const epoch = useScopeEpoch()
  const query = useQuery({ queryKey: ['nexus', 'vault', 'uses', epoch], queryFn: () => call('nexus.vaultUses'), retry: false, gcTime: 0 })
  const uses = query.data
  const save = () => void call('app.saveFile', { name: 'nexus-activity.csv', data: base64Of(new TextEncoder().encode(usesCsv(uses ?? []))) }).catch(failed("Couldn't export the activity"))
  return (
    <One from={NAME} back={back} title="Activity" hint="Each time a login or the card was used." action={!!uses?.length && <Button size="sm" onClick={save}>Export</Button>}>
      <Loaded query={query} what="the activity">
        {(entries) => (
          <Section>
            {entries?.map((use, n) => <Row key={`${use.at} ${n}`} label={use.what} hint={[at(use.at), use.with && `With ${use.with}`, use.approved && `Approved: ${use.approved}`, use.result].filter(Boolean).join(' · ')} />)}
            {!entries?.length && <Row label="Nothing yet" />}
          </Section>
        )}
      </Loaded>
    </One>
  )
}
