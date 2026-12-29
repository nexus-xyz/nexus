import { useState } from 'react'
import type { RemoteController, RemoteLink, RemoteView } from '@shared/contract'
import { Row, Section, Status } from '@/features/settings'
import { signIn } from '@/models/account'
import { setPrefs, useDesktop } from '@/models/desktop'
import { platform } from '@/services/platform'
import { Button, Spinner, Switch } from '@/ui'
import { answerDevice, requestApproval, sameNetwork, turnOff, turnOn } from './act'
import { ago, nameOf, STORED } from './questions'
import { useRemote } from './state'

// Settings › This computer › Remote control: the GPUI app's Settings › Devices, "Phone control"
// (crates/nexus-desktop-pages/src/devices/view.rs). The window reads the state on its own (./state.ts).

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

/** One line for the link that phones reach this computer by. */
export function linkLine(link: RemoteLink | undefined): { tone: 'good' | 'waiting' | 'bad' | 'quiet'; text: string } {
  if (!link || link.state === 'off') return { tone: 'quiet', text: 'Off' }
  if (link.state === 'connecting') return { tone: 'waiting', text: 'Connecting…' }
  if (link.state === 'error') return { tone: 'bad', text: `Can't be reached: ${REASONS[link.reason] ?? "Nexus can't be reached"}` }
  return { tone: 'good', text: link.phones === 0 ? 'Ready' : link.phones === 1 ? 'Ready · 1 phone connected' : `Ready · ${link.phones} phones connected` }
}

/** The switch's line: other devices connect only while it is on (devices/gateway_trust.rs `control_detail`). */
function detail(view: RemoteView, on: boolean): string {
  const words = whatItDoes(view, on)
  // An organization that keeps sessions end-to-end encrypted gives its servers nothing to read.
  return on || view.control?.endToEnd === true ? words : `${words} ${STORED}`
}
function whatItDoes(view: RemoteView, on: boolean): string {
  if (view.device.trust === 'gateway') return on ? 'Devices signed in to your account can start and continue sessions on this computer. Turn off to stop them.' : 'Turn on to let devices signed in to your account start and continue sessions on this computer.'
  return on ? 'Your trusted devices can start and continue sessions on this computer. Commands stay encrypted.' : 'Turn on to let all your trusted devices start and continue sessions on this computer. Commands stay encrypted.'
}

const grouped = (code: string) => code.replace(/(.{4})(?=.)/g, '$1 ')

export function RemoteControl() {
  const view = useRemote((s) => s.view)
  if (!view) {
    return (
      <Section>
        <Row label="Remote control">
          <Spinner size={14} />
        </Row>
      </Section>
    )
  }
  if (view.blocked) return <Blocked why={view.blocked} />
  return (
    <>
      <Switches view={view} />
      {view.control?.enabled && <Devices view={view} />}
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
        {why === 'signed-out' && <Button onClick={() => void signIn()}>Sign in</Button>}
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
    <p role="alert" className="text-sm text-destructive">
      {refused}
    </p>
  ) : null
  return { busy, act, said }
}

function Switches({ view }: { view: RemoteView }) {
  const { busy, act, said } = useAct()
  const control = view.control
  const on = !!control?.enabled
  const link = linkLine(control?.link)
  // On since before servers kept sessions: phones reach this computer only once the person agrees to that.
  const older = on && control?.consent !== true && control?.endToEnd === false
  // Until this computer is one of the person's devices, there is no Remote control to turn on.
  const setUp = view.device.state !== 'trusted' && !control?.available
  return (
    <Section
      foot={on ? 'On your phone, open Nexus and sign in with the same account. This computer shows up there.' : undefined}
    >
      {setUp && <SetUp view={view} busy={busy === 'setup'} request={act('setup', requestApproval)} />}
      <Row anchor="remote-control" label="Remote control" hint={control?.available ? detail(view, on) : undefined} lock={control && !control.available ? (control.reason ?? true) : undefined}>
        {busy === 'switch' && <Spinner size={14} />}
        <Switch label="Remote control" checked={on} disabled={!control?.available || !!busy} onCheckedChange={(next) => void act('switch', () => (next ? turnOn(view) : turnOff()))()} />
      </Row>
      {older && (
        <Row label="Your phone can't reach this computer yet" hint={STORED}>
          <Button loading={busy === 'older'} disabled={!!busy} onClick={() => void act('older', () => turnOn(view))()}>
            Finish turning on
          </Button>
        </Row>
      )}
      {on && !older && (
        <Row label="Connection" hint={control?.presence ?? control?.pairing}>
          <Status tone={link.tone}>{link.text}</Status>
        </Row>
      )}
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
      <Row label="Waiting for approval" hint={`Approve this computer in Nexus on your phone or another computer you use.${code ? ` It shows the code ${code}.` : ''}`}>
        <Status tone="waiting">Waiting</Status>
      </Row>
    )
  }
  return (
    <Row label="Connect this computer to your devices" hint="Approve it once on your phone or another computer you use. Then it can be controlled from there.">
      <Button loading={busy} onClick={request}>
        Request approval
      </Button>
    </Row>
  )
}

function Devices({ view }: { view: RemoteView }) {
  const { busy, act, said } = useAct()
  const asks = view.control?.asks ?? []
  const controllers = view.control?.controllers ?? []
  return (
    <Section title="Devices that can control this computer" anchor="remote-devices">
      {asks.map((ask) => (
        <Row key={`ask-${ask.deviceId}`} label={nameOf(ask)} hint={`Asked ${ago(ask.askedAt)} to control this computer`}>
          <Button disabled={!!busy} onClick={() => void act(ask.deviceId, () => answerDevice(ask.deviceId, 'decline'))()}>
            Don't allow
          </Button>
          <Button variant="primary" loading={busy === ask.deviceId} disabled={!!busy} onClick={() => void act(ask.deviceId, () => answerDevice(ask.deviceId, 'allow'))()}>
            Allow
          </Button>
        </Row>
      ))}
      {controllers.map((one) => (
        <Controller key={one.deviceId} one={one} name={view.names[one.deviceId]} busy={busy === one.deviceId} disabled={!!busy} answer={(answer) => void act(one.deviceId, () => answerDevice(one.deviceId, answer))()} />
      ))}
      {asks.length === 0 && controllers.length === 0 && <Row label="No other device can control this computer yet" hint="Sign in to Nexus on your phone with the same account." />}
      {said}
    </Section>
  )
}

function Controller({ one, name, busy, disabled, answer }: { one: RemoteController; name?: string; busy: boolean; disabled: boolean; answer(answer: 'allow' | 'remove'): void }) {
  const facts = [one.connectedHere && 'Connected here', one.lastUsed && `Last used ${ago(one.lastUsed)}`, !one.lastUsed && one.lastLinked && `Last connected ${ago(one.lastLinked)}`].filter(Boolean).join(' · ')
  return (
    <Row label={name || (one.browser ? 'A browser' : 'A device')} hint={facts || undefined}>
      <Status tone={one.allowed ? 'good' : 'quiet'}>{one.allowed ? 'Can control' : "Can't control now"}</Status>
      <Button loading={busy} disabled={disabled} onClick={() => answer(one.allowed ? 'remove' : 'allow')}>
        {one.allowed ? 'Remove' : 'Allow'}
      </Button>
    </Row>
  )
}
