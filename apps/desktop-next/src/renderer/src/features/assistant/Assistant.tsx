import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { Block, confirm, Loaded, Row, SaveButton, Section, useSave, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { askPauseNexus } from '@/models/nexusState'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Input, Select, Switch } from '@/ui'
import { type ApprovalsView, LEVELS, type PrivacyView, type Trust, type TrustLevel } from '@shared/nexus-agent/settings'
import { Accounts } from './Accounts'
import { Meetings, RunsOn } from './Where'
import { AlertPage, Alerts, MorningLook } from './Alerts'
import { useApprovals, usePrivacy } from './parts'
import { VaultPage, VaultRow } from './Vault'
import { dollars, LEVEL, mostLine, ruleName, ruleTo, spendLine, tiers } from './words'

const day = (at: string) => new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' })
const done = (text: string) => notify(text, { tone: 'success' })

/** What Nexus may do alone, what it asks for, and what it can reach. */
export function Permissions() {
  const web = useWeb()
  const approvals = useApprovals()
  const privacy = usePrivacy()
  const [alert, setAlert] = useState<string>()
  const [vault, setVault] = useState(false)
  if (alert) return <AlertPage id={alert} back={() => setAlert(undefined)} />
  if (vault) return <VaultPage back={() => setVault(false)} />
  return (
    <>
      {privacy.data && <Pause view={privacy.data} />}
      <RunsOn />
      <Meetings />
      <Loaded query={approvals} what="the approvals" rows={5}>
        {(view) => (view ? <Approvals view={view} /> : <Section><Row anchor="approvals" label="Approvals" open={() => web.open('/agent?view=approvals')} away /></Section>)}
      </Loaded>
      <MorningLook />
      <Alerts open={setAlert} />
      <Loaded query={privacy} what="the connected accounts">
        {(view) => (view ? <Accounts view={view} /> : <Section><Row anchor="privacy" label="Connected accounts" open={() => web.open('/agent?view=privacy')} away /></Section>)}
      </Loaded>
      <VaultRow open={() => setVault(true)} />
    </>
  )
}

function Pause({ view: { pause } }: { view: PrivacyView }) {
  const save = useSave(['nexus'])
  return (
    <Section anchor="pause">
      {pause.paused ? (
        <Row label="Nexus is paused" hint="Nothing runs until you resume it.">
          {save.error && save.status}
          <Button size="sm" variant="primary" loading={save.busy} onClick={() => void save.save(() => call('nexus.pause', { paused: false }), 'Nexus runs again.')}>
            Resume
          </Button>
        </Row>
      ) : (
        <Row label="Pause Nexus" hint="Stops all its work until you resume.">
          <Button size="sm" onClick={() => askPauseNexus()}>
            Pause
          </Button>
        </Row>
      )}
    </Section>
  )
}

function Approvals({ view }: { view: ApprovalsView }) {
  const { personal } = useAccess()
  return (
    <>
      <Section title="Approvals" anchor="approvals">
        {view.tiers ? (
          <>
            {tiers(view, personal).map(({ label, hint, items }) => (
              <Block key={label} label={label} hint={hint}>
                <ul className="grid list-disc grid-cols-1 gap-x-8 gap-y-1 pl-4 text-sm text-secondary marker:text-faint sm:grid-cols-2">
                  {items.map((item) => (
                    <li key={item}>{item}</li>
                  ))}
                </ul>
              </Block>
            ))}
          </>
        ) : (
          <Row label="Every change asks first" hint="Reading does not." />
        )}
        {view.expiresAfterMinutes !== undefined && (
          <Row label="Approval timeout" hint="Without an answer in time, nothing is done.">
            <span className="text-sm text-muted-foreground tabular-nums">{view.expiresAfterMinutes === 1 ? '1 minute' : `${view.expiresAfterMinutes} minutes`}</span>
          </Row>
        )}
      </Section>
      {view.tiers && <Spend key={view.spendLimitUsd} view={view} />}
      {view.signs !== undefined && <Signs on={view.signs} />}
      <Learned rules={view.rules} />
      {/* Nobody else is in a personal account. */}
      {view.trust && !personal && <People trust={view.trust} cap={view.trustCap} />}
    </>
  )
}

function Spend({ view }: { view: ApprovalsView }) {
  const { personal } = useAccess()
  const start = view.spendLimitUsd.replace(/\.00$/, '')
  const [typed, setTyped] = useState(start)
  const [wrong, setWrong] = useState<string>()
  const save = useSave(['nexus', 'approvals'])
  const submit = () => {
    const line = spendLine(typed, view.maxSpendLimitUsd, personal)
    setWrong('wrong' in line ? line.wrong : undefined)
    if ('usd' in line) void save.save(() => call('nexus.setSpendLine', { usd: line.usd }), 'Saved the purchase limit.')
  }
  const changed = typed.trim() !== start
  return (
    <Section title="Purchase limit" anchor="spend">
      <form onSubmit={(event) => (event.preventDefault(), submit())}>
        <Row
          label="Limit for one purchase"
          hint={wrong ? <span role="alert" className="text-destructive">{wrong}</span> : `Up to it, Nexus asks in the session. Over it, you always confirm in Nexus. ${mostLine(view.maxSpendLimitUsd, personal)}`}
        >
          {save.error && save.status}
          <SaveButton type="submit" changed={changed} loading={save.busy} />
          {view.ownLine && !changed && (
            <Button size="sm" variant="ghost" onClick={() => void save.save(() => call('nexus.setSpendLine', { usd: null }), 'The default limit is back.')}>
              Use default ({dollars(view.defaultSpendLimitUsd)})
            </Button>
          )}
          <Input unit="$" inputMode="decimal" aria-label="Limit for one purchase, in dollars" aria-invalid={!!wrong} className="w-24" value={typed} onChange={(event) => (setTyped(event.target.value), setWrong(undefined))} />
        </Row>
      </form>
    </Section>
  )
}

function Signs({ on }: { on: boolean }) {
  const save = useSave(['nexus', 'approvals'])
  const label = 'Add “Sent using Nexus” to messages'
  return (
    <Section title="Messages" anchor="sign">
      <Row label={label}>
        {save.error && save.status}
        <Switch label={label} disabled={save.busy} checked={on} onCheckedChange={(on) => void save.save(() => call('nexus.setSigns', { on }))} />
      </Row>
    </Section>
  )
}

function Learned({ rules }: { rules: ApprovalsView['rules'] }) {
  const forget = (title: string, body: string, id?: string) =>
    confirm({ title, body, action: id ? 'Remove' : 'Remove all', danger: true, run: () => call('nexus.forgetRules', { id }).then(() => done('Nexus asks first again.')) })
  return (
    <Section
      title="Always allowed"
      hint="What you approved with “Allow always”."
      anchor="learned"
      action={
        rules.length > 1 && (
          <Button size="sm" onClick={() => forget('Remove all of them?', `Nexus asks first again for these ${rules.length} kinds of change.`)}>
            Remove all
          </Button>
        )
      }
    >
      {rules.map((rule) => (
        <Row key={rule.id} label={ruleName(rule)} hint={`${ruleTo(rule)} · Since ${day(rule.since)}`}>
          <Button size="sm" aria-label={`Remove ${ruleName(rule)}, ${ruleTo(rule)}`} onClick={() => forget(`Ask first again for “${ruleName(rule)}”?`, `${ruleTo(rule)}. Nexus asks before the next one.`, rule.id)}>
            Remove
          </Button>
        </Row>
      ))}
      {rules.length === 0 && <Row label="Nothing yet" />}
    </Section>
  )
}

function People({ trust, cap }: { trust: Trust[]; cap: TrustLevel }) {
  const access = useAccess()
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), retry: false }).data
  const save = useSave(['nexus', 'approvals'])
  const set = (userId: string, level: TrustLevel) => void save.save(() => call('nexus.setTrust', { userId, level }))
  const nameOf = (userId: string) => {
    const found = members?.find((one) => one.userId === userId)
    return found ? found.name || found.email : members ? 'Someone no longer in your organization' : 'A member of your organization'
  }
  const others = members?.filter((one) => one.userId !== access.userId && !trust.some(({ userId }) => userId === one.userId)) ?? []
  return (
    <Section
      title="People"
      hint={`Whether Nexus may message someone without asking. Everyone else is “${LEVEL.ask_first.label}”.`}
      foot="A first message, a message outside your organization and a payment always ask."
      anchor="trust"
      action={save.status}
    >
      {trust.map(({ userId, level, effective }) => (
        <Row key={userId} label={nameOf(userId)} hint={effective === level ? LEVEL[level].hint : `Your organization allows up to “${LEVEL[cap].label}”, so it acts as “${LEVEL[effective].label}”.`}>
          <Select
            label={`Permission for ${nameOf(userId)}`}
            value={level}
            disabled={save.busy}
            onValueChange={(next) => set(userId, next)}
            options={LEVELS.map((one) => ({ value: one, label: LEVEL[one].label, disabled: LEVELS.indexOf(one) > LEVELS.indexOf(cap) }))}
          />
        </Row>
      ))}
      {others.length > 0 && (
        <Row label="Add a person">
          {/* They start where they are now: it asks. */}
          <Select label="Add a person" placeholder="Choose a person" value={undefined} disabled={save.busy} onValueChange={(userId: string) => set(userId, 'ask_first')} options={others.map((one) => ({ value: one.userId, label: one.name || one.email }))} />
        </Row>
      )}
      {trust.length === 0 && others.length === 0 && <Row label="No one to add" />}
    </Section>
  )
}
