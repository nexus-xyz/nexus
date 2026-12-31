import { useState } from 'react'
import { useAim } from '@/ui/aim'
import { showHidden } from '@shared/links'
import type { RemoteController, RemoteLink, RemoteShown, RemoteView } from '@shared/contract'
import { Row, Section, Status } from '@/features/settings'
import { signIn, useAccount } from '@/models/account'
import { useConnection } from '@/models/connection'
import { setPrefs, useDesktop } from '@/models/desktop'
import { platform } from '@/services/platform'
import { Button, Input, Spinner, Switch } from '@/ui'
import { answerDevice, approveDevice, confirmApprover, requestApproval, sameNetwork, trustGateway, turnOff, turnOn } from './act'
import { ago, nameOf, STORED } from './questions'
import { readRemote, useRemote } from './state'

// Settings › Remote control.
// The window reads the state on its own (./state.ts).

const REASONS: Record<string, string> = {
  signed_out: 'signed out of Nexus',
  revoked: 'this computer is not a trusted device',
  replaced: 'another app took over Remote control on this computer',
  proxy: 'the proxy refused the connection',
  gateway_restart: 'Nexus is restarting',
  remote_control_off: 'Remote control is off',
  policy: 'your organization keeps session content on this computer',
  device_approval_required: 'approve this device from one of your trusted devices',
}

/** What this computer's trust setup waits for from the person here. Null: nothing. */
export type Step = { kind: 'opt-in' } | { kind: 'confirm'; approver: RemoteShown }
export function stepOf(view: RemoteView): Step | null {
  const setup = view.setup
  if (!setup || setup.followed !== 'approvals') return null
  // Gateway vouches for the person's devices once they agree here: then there is no approver to confirm.
  if (setup.offered === 'gateway') return { kind: 'opt-in' }
  const { approver } = setup
  return approver.state === 'unconfirmed' ? { kind: 'confirm', approver: { id: approver.id, name: approver.name, code: approver.code } } : null
}

/** Why phones can't reach this computer, when its trust setup is the cause. The engine says only "network" then. */
function setupReason(view: RemoteView): string | undefined {
  const step = stepOf(view)
  if (step?.kind === 'confirm') return 'confirm the code below'
  if (step?.kind === 'opt-in') return 'choose how your devices are trusted'
  if (view.setup?.approver.state === 'untrusted') return REASONS.revoked
  return undefined
}

/** One line for the link that phones reach this computer by. `setup`: the reason when the trust setup is the cause. */
export function linkLine(link: RemoteLink | undefined, setup?: string): { tone: 'good' | 'waiting' | 'bad' | 'quiet'; text: string } {
  if (!link || link.state === 'off') return { tone: 'quiet', text: 'Off' }
  if (link.state === 'connecting') return { tone: 'waiting', text: 'Connecting…' }
  if (link.state === 'error') return { tone: 'bad', text: `Can't be reached: ${(link.reason === 'network' && setup) || (REASONS[link.reason] ?? "Nexus can't be reached")}` }
  return { tone: 'good', text: link.phones === 0 ? 'Ready' : link.phones === 1 ? 'Ready · 1 phone connected' : `Ready · ${link.phones} phones connected` }
}

/** The trust this computer follows: Gateway's only once the person agreed here. */
const trustOf = (view: RemoteView) => view.setup?.followed ?? view.device.trust

/** The switch's line: other devices connect only while it is on (devices/gateway_trust.rs `control_detail`). */
function detail(view: RemoteView, on: boolean): string {
  const words = whatItDoes(view, on)
  // An organization that keeps sessions end-to-end encrypted gives its servers nothing to read.
  return on || view.control?.endToEnd === true ? words : `${words} ${STORED}`
}
function whatItDoes(view: RemoteView, on: boolean): string {
  if (trustOf(view) === 'gateway') return on ? 'Devices signed in to your account can start and continue sessions on this computer. Turn off to stop them.' : 'Turn on to let devices signed in to your account start and continue sessions on this computer.'
  return on ? 'Your trusted devices can start and continue sessions on this computer. Commands stay encrypted.' : 'Turn on to let all your trusted devices start and continue sessions on this computer. Commands stay encrypted.'
}

const grouped = (code: string) => code.replace(/(.{4})(?=.)/g, '$1 ')

export function RemoteControl() {
  const view = useRemote((s) => s.view)
  const failed = useRemote((s) => s.failed)
  const account = useAccount((s) => s.auth.status)
  const engine = useConnection((s) => s.state)
  if (account === 'signed-out') return <Blocked why="signed-out" />
  if (engine !== 'ready' && engine !== 'starting') return <Blocked why="engine" />
  if (!view && !failed) {
    return (
      <Section>
        <Row label="Remote control">
          <Spinner size={14} />
        </Row>
      </Section>
    )
  }
  return (
    <>
      {failed && (
        <Section>
          <Row label={view ? "Couldn't refresh Remote control" : "Couldn't load Remote control"}>
            <Button size="sm" onClick={() => void readRemote()}>Try again</Button>
          </Row>
        </Section>
      )}
      {/* A missed refresh keeps the typed code, but the controls wait for a current answer. */}
      {view && (
        <fieldset disabled={failed} className="min-w-0">
          {view.blocked ? <Blocked why={view.blocked} /> : (
            <>
              <Switches view={view} />
              {view.control?.enabled && <Devices view={view} />}
            </>
          )}
        </fieldset>
      )}
    </>
  )
}

function Blocked({ why }: { why: NonNullable<RemoteView['blocked']> }) {
  const words = {
    'signed-out': { label: 'Sign in to use Remote control', hint: 'Then your phone can start and continue sessions on this computer.' },
    engine: { label: "Remote control isn't available right now", hint: "Nexus isn't running sessions on this computer. It starts again on its own." },
    update: { label: 'Update Nexus to use Remote control', hint: 'This version of the Nexus service on this computer is too old for Remote control.' },
  }[why]
  return (
    <Section>
      <Row label={words.label} hint={words.hint}>
        {why === 'signed-out' && <Button size="sm" onClick={() => void signIn()}>Sign in</Button>}
      </Row>
    </Section>
  )
}

/** A press that waits for the engine, and says when it was refused. */
function useAct() {
  const [busy, setBusy] = useState<string>()
  const [refused, setRefused] = useState('')
  const act = (name: string, run: () => Promise<unknown>) => async () => {
    setBusy(name)
    setRefused('')
    try {
      await run()
    } catch (error) {
      setRefused((error as Error).message)
    } finally {
      setBusy(undefined)
    }
  }
  const said = refused ? (
    <p role="alert" className="py-2.5 text-sm text-destructive">
      {refused}
    </p>
  ) : null
  return { busy, act, said }
}

function Switches({ view }: { view: RemoteView }) {
  const { busy, act, said } = useAct()
  const control = view.control
  const on = !!control?.enabled
  const link = linkLine(control?.link, setupReason(view))
  // On since before servers kept sessions: phones reach this computer only once the person agrees to that.
  const older = on && control?.consent !== true && control?.endToEnd === false
  // Until this computer is one of the person's devices, there is no Remote control to turn on.
  const setUp = view.device.state !== 'trusted' && !control?.available
  const step = stepOf(view)
  const stepRow = step && <TrustStep step={step} busy={busy === 'step'} disabled={!!busy} act={(run) => void act('step', run)()} />
  return (
    <Section
      foot={on && !older ? 'On your phone, open Nexus and sign in with the same account. This computer shows up there.' : undefined}
    >
      {setUp && <SetUp view={view} busy={busy === 'setup'} request={act('setup', requestApproval)} />}
      {!on && stepRow}
      <Row anchor="remote-control" label="Remote control" hint={control?.available ? detail(view, on) : undefined} lock={control && !control.available ? (control.reason ?? true) : undefined}>
        {busy === 'switch' && <Spinner size={14} />}
        <Switch label="Remote control" checked={on} disabled={!control?.available || !!busy} onCheckedChange={(next) => void act('switch', () => (next ? turnOn(view) : turnOff()))()} />
      </Row>
      {older && (
        <Row label="Your phone can't reach this computer yet" hint={STORED}>
          <Button size="sm" loading={busy === 'older'} disabled={!!busy} onClick={() => void act('older', () => turnOn(view))()}>
            Finish turning on
          </Button>
        </Row>
      )}
      {on && !older && (
        <Row label="Connection" hint={step ? undefined : (control?.presence ?? control?.pairing)}>
          <Status tone={link.tone}>{link.text}</Status>
        </Row>
      )}
      {on && stepRow}
      {on && <KeepAwake />}
      {on && (
        <Row anchor="same-network" label="Faster on the same network" hint="Phones on this computer's network connect to it directly. When that fails, they use the encrypted relay.">
          <Switch label="Faster on the same network" checked={!!control?.sameNetwork} disabled={!!busy} onCheckedChange={(next) => void act('network', () => sameNetwork(next))()} />
        </Row>
      )}
      {said}
    </Section>
  )
}

/** The installed app's main keeps the computer awake (src/main/awake.ts): a browser has no say in it. */
function KeepAwake() {
  const prefs = useDesktop((s) => s.state?.prefs)
  if (!platform().has.desktop || !prefs) return null
  return (
    <Row anchor="remote-awake" label="Keep this computer awake while Remote control is on" hint="So your phone always reaches it. On a laptop, only while it's plugged in. While Remote control is on, a running turn keeps it awake either way.">
      <Switch label="Keep this computer awake while Remote control is on" checked={prefs.keepAwakeRemote} onCheckedChange={(keepAwakeRemote) => void setPrefs({ keepAwakeRemote })} />
    </Row>
  )
}

/** This computer is not one of the person's trusted devices yet. */
function SetUp({ view, busy, request }: { view: RemoteView; busy: boolean; request(): void }) {
  const code = view.device.code && grouped(view.device.code)
  if (view.device.state === 'pending') {
    return (
      <Row label="Waiting for approval" hint={<>Approve this computer in Nexus on your phone or another computer you use.{code && <span className="block font-mono text-sm whitespace-nowrap text-foreground tabular-nums">{code}</span>}</>}>
        <Status tone="waiting">Waiting</Status>
      </Row>
    )
  }
  return (
    <Row label="Connect this computer to your devices" hint="Approve it once on your phone or another computer you use. Then it can be controlled from there.">
      <Button size="sm" loading={busy} onClick={request}>
        Request approval
      </Button>
    </Row>
  )
}

/** What the trust setup waits for (`stepOf`), with the press that does it. */
function TrustStep({ step, busy, disabled, act }: { step: Step; busy: boolean; disabled: boolean; act(run: () => Promise<unknown>): void }) {
  if (step.kind === 'opt-in') {
    return (
      <Row
        anchor="remote-trust"
        label="Trust the devices you sign in on"
        hint="Nexus can vouch for each device you sign in on with this account. Then your phone can control this computer without codes to compare. Until you choose this, you approve each new device here."
      >
        <Button size="sm" variant="primary" loading={busy} disabled={disabled} onClick={() => act(trustGateway)}>
          Trust signed-in devices
        </Button>
      </Row>
    )
  }
  const { approver } = step
  const name = approver.name || 'The device'
  return (
    <Row
      anchor="remote-approver"
      label={`Confirm the code of ${approver.name || 'the device that approved this computer'}`}
      hint={`${name} approved this computer. Check that ${approver.name || 'it'} shows this code in Nexus. Your phone reaches this computer only after you confirm. If the code is different, don't confirm.`}
    >
      <span className="font-mono text-sm tabular-nums">{grouped(approver.code)}</span>
      <Button size="sm" variant="primary" loading={busy} disabled={disabled} onClick={() => act(() => confirmApprover(approver.id))}>
        Confirm
      </Button>
    </Row>
  )
}

/** Under approvals, a new phone waits until a trusted device approves it by the code the phone shows. */
function ApproveDevice({ busy, disabled, act }: { busy: boolean; disabled: boolean; act(run: () => Promise<unknown>): void }) {
  const [code, setCode] = useState('')
  const [approved, setApproved] = useState('')
  const approve = () =>
    act(async () => {
      setApproved('')
      const name = await approveDevice(code)
      setCode('')
      setApproved(name || 'The device')
    })
  return (
    <Row anchor="remote-approve" label="Approve a new device" hint={approved ? `${approved} is approved.` : 'Sign in to Nexus on it with the same account. Then type the code it shows.'}>
      <Input
        aria-label="Code of the new device"
        data-long
        className="w-48! font-mono"
        placeholder="XXXX XXXX XXXX XXXX"
        value={code}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => setCode(event.target.value)}
        onKeyDown={(event) => event.key === 'Enter' && code.trim() && !disabled && approve()}
      />
      <Button size="sm" loading={busy} disabled={disabled || !code.trim()} onClick={approve}>
        Approve
      </Button>
    </Row>
  )
}

function Devices({ view }: { view: RemoteView }) {
  const { busy, act, said } = useAct()
  const asks = view.control?.asks ?? []
  const controllers = view.control?.controllers ?? []
  // Only a trusted computer whose own approval this person confirmed can approve another device.
  const approves = trustOf(view) === 'approvals' && (view.setup?.approver.state === 'root' || view.setup?.approver.state === 'confirmed')
  return (
    <Section title="Devices that can control this computer" anchor="remote-devices">
      {approves && <ApproveDevice busy={busy === 'approve'} disabled={!!busy} act={(run) => void act('approve', run)()} />}
      {asks.map((ask, index) => (
        <Row key={`ask-${ask.deviceId}`} label={showHidden(nameOf(ask))} hint={`Asked ${ago(ask.askedAt)} to control this computer`}>
          <Button size="sm" loading={busy === `decline:${ask.deviceId}`} disabled={!!busy} onClick={act(`decline:${ask.deviceId}`, () => answerDevice(ask.deviceId, 'decline'))}>
            Don't allow
          </Button>
          <Allow position={`${ask.deviceId}:${ask.askedAt}:${approves}:${index}`} primary busy={busy === `allow:${ask.deviceId}`} disabled={!!busy} run={act(`allow:${ask.deviceId}`, () => answerDevice(ask.deviceId, 'allow'))} />
        </Row>
      ))}
      {controllers.map((one, index) => (
        <Controller key={one.deviceId} position={`${one.deviceId}:${approves}:${asks.length}:${index}`} one={one} name={view.names[one.deviceId]} busy={busy === one.deviceId} disabled={!!busy} answer={(answer) => void act(one.deviceId, () => answerDevice(one.deviceId, answer))()} />
      ))}
      {asks.length === 0 && controllers.length === 0 && <Row label="No other device can control this computer yet" hint={approves ? 'Sign in to Nexus on your phone with the same account. Then approve it above with the code it shows.' : 'Sign in to Nexus on your phone with the same account.'} />}
      {said}
    </Section>
  )
}

/** Give each device a fresh press when its row moves or becomes available again. */
function Allow({ position, primary, busy, disabled, run }: { position: string; primary?: boolean; busy: boolean; disabled: boolean; run(): void }) {
  const failed = useRemote((s) => s.failed)
  const aim = useAim(position, !disabled && !failed)
  return <Button size="sm" variant={primary ? 'primary' : 'secondary'} loading={busy} disabled={disabled} {...aim(run)}>Allow</Button>
}

function Controller({ one, name, position, busy, disabled, answer }: { position: string; one: RemoteController; name?: string; busy: boolean; disabled: boolean; answer(answer: 'allow' | 'remove'): void }) {
  const facts = [one.connectedHere && 'Connected here', one.lastUsed && `Last used ${ago(one.lastUsed)}`, !one.lastUsed && one.lastLinked && `Last connected ${ago(one.lastLinked)}`].filter(Boolean).join(' · ')
  return (
    <Row label={name ? showHidden(name) : (one.browser ? 'A browser' : 'A device')} hint={facts || undefined}>
      <Status tone={one.allowed ? 'good' : 'quiet'}>{one.allowed ? 'Can control' : "Can't control now"}</Status>
      {one.allowed ? (
        <Button size="sm" loading={busy} disabled={disabled} onClick={() => answer('remove')}>Remove</Button>
      ) : (
        <Allow position={position} busy={busy} disabled={disabled} run={() => answer('allow')} />
      )}
    </Row>
  )
}
