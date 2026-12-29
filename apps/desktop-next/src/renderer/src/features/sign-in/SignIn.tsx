import { useQuery } from '@tanstack/react-query'
import { Copy, ExternalLink, Link, Mail } from 'lucide-react'
import { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import type { DeviceCode, SignInWay } from '@shared/contract'
import { Corner, Frame, type FrameProps, useJoined } from '@/features/stage'
import { cn } from '@/lib/cn'
import { plain, useDesktop } from '@/models/desktop'
import { cancelSignIn, continueWithoutAccount, signIn, signInWithKey, signOut, useAccount, useSignedIn } from '@/models/account'
import { useNotAllowed } from '@/models/connection'
import { failed } from '@/models/notices'
import { call, platform } from '@/services/platform'
import { leaveFor, site } from '@/services/site'
import google from '@/ui/assets/google.svg?url&no-inline'
import { Button, FieldLabel, Input, RunDown, Swap } from '@/ui'

/** The browser opens, and the person signs in there. A server from before that gives a code to type there. An API key works too. */
export function SignIn() {
  const device = useAccount((s) => s.device)
  const expired = useAccount((s) => s.auth.status === 'signed-out' && !!s.auth.expired)
  const [way, setWay] = useState<SignInWay>()
  const [state, setState] = useState<'idle' | 'waiting' | 'expired' | 'key'>('idle')
  const [error, setError] = useState<string>()
  const online = useOnline()
  // The first of the steps, also for somebody who came back to it from the next one.
  const first = useDesktop((s) => !!s.state && s.state.prefs.onboarding !== 'done')

  /** The try on screen. One that was cancelled says nothing when it ends. */
  const run = useRef(0)

  async function start(way?: SignInWay) {
    const mine = ++run.current
    setWay(way)
    setError(undefined)
    setState('waiting')
    try {
      await signIn(way)
    } catch (refused) {
      if (mine !== run.current) return
      const { message } = plain(refused)
      setState(/expired/i.test(message) ? 'expired' : 'idle')
      if (!/cancel|expired/i.test(message)) setError(message)
    } finally {
      if (mine === run.current) useAccount.setState({ device: null })
    }
  }

  /** At once, also while the code is still on its way. */
  function cancel() {
    run.current++
    setState('idle')
    useAccount.setState({ device: null })
    void cancelSignIn()
  }
  const idle = () => setState('idle')
  // One whose sign-in expired gets back to their own sessions first: without an account those are not there.
  // Without an account there are only the sessions of this computer.
  const notAllowed = useNotAllowed()
  const without = platform().has.withoutAccount && !notAllowed && !expired
  const [leaving, setLeaving] = useState(false)
  async function goWithout() {
    setLeaving(true)
    setError(undefined)
    try {
      await continueWithoutAccount()
    } catch (refused) {
      setError(plain(refused).message)
    } finally {
      setLeaving(false)
    }
  }

  if (!platform().has.signIn) return <OnSite expired={expired} />
  if (state === 'key') return <Key back={idle} />
  if (state === 'waiting' && device) return <InBrowser device={device} cancel={cancel} />
  if (state === 'expired')
    return (
      <Door key="expired" title="This code expired" back={{ run: idle }} next={{ label: 'Get a new code', run: () => void start(way) }} />
    )
  const asking = state === 'waiting'
  return (
    <Door
      key="start"
      title={expired ? 'Your sign-in expired' : first ? 'Welcome to Nexus' : 'Sign in to Nexus'}
      error={error ?? (!online && "You're offline. Connect to the internet to sign in.")}
      next={asking ? { label: 'Opening your browser…', busy: true, run: () => {} } : { label: 'Continue with Google', mark: <GoogleMark />, run: () => void start('google') }}
      under={
        asking ? (
          <Button variant="ghost" className="w-full text-muted-foreground" onClick={cancel}>
            Cancel
          </Button>
        ) : (
          <>
            <Button icon={Mail} className="h-10 w-full" onClick={() => void start('email')}>
              Continue with email
            </Button>
            <div className="mt-2 flex justify-center gap-1">
              {without && (
                <Button size="sm" variant="ghost" className="text-muted-foreground" loading={leaving} onClick={() => void goWithout()}>
                  Continue without an account
                </Button>
              )}
              <Button size="sm" variant="ghost" className="text-muted-foreground" onClick={() => (setError(undefined), setState('key'))}>
                Use an API key
              </Button>
            </div>
          </>
        )
      }
    >
      {expired ? 'Nothing was lost.' : first && 'Sign in or create your account.'}
    </Door>
  )
}

const GoogleMark = () => <img src={google} alt="" className="size-4" />

const onNetwork = (tell: () => void) => {
  for (const name of ['online', 'offline']) window.addEventListener(name, tell)
  return () => ['online', 'offline'].forEach((name) => window.removeEventListener(name, tell))
}
const useOnline = () => useSyncExternalStore(onNetwork, () => navigator.onLine)

/** On the website. Its own pages sign the person in, and come back to this view. The website asks who it is before it
 *  opens the app, so this shows only when something changed while the page was open. */
function OnSite({ expired }: { expired: boolean }) {
  const noAccess = useAccount((s) => s.auth.status === 'signed-out' && !!s.auth.noAccess)
  if (noAccess)
    return (
      <Door key="no-access" title={`You no longer have access to ${site?.org ?? 'this organization'}`} skip={{ label: 'Sign out', run: () => void signOut() }} next={{ label: 'Choose an organization', run: () => leaveFor(CHOOSE) }}>
        Go to one of your own organizations, or ask an admin there to invite you.
      </Door>
    )
  return (
    <Door key="site" title={expired ? 'Your sign-in expired' : 'Sign in to Nexus'} next={{ label: 'Sign in', run: () => void signIn() }}>
      {expired ? 'Sign in again to get back to where you were. What you wrote is kept.' : 'Sign in to see your sessions and projects.'}
    </Door>
  )
}

/** The website's page with the person's organizations. */
const CHOOSE = '/app/select-org'

/** Signed in, and in no organization: nothing of the app works without one, and a sign-in is for one. */
export function NoOrganization() {
  const account = useSignedIn()
  return (
    <Door
      title="You're not in an organization yet"
      skip={platform().has.signIn ? { label: 'Sign in again', run: () => void signOut() } : undefined}
      next={{ label: 'Create or join one', run: () => (site ? leaveFor(CHOOSE) : void call('app.openExternal', { url: `${account?.ui}/app/select-org` })) }}
    >
      {account?.email ? `${account.email} has none. ` : ''}
      {site ? 'Create or join one to start.' : 'Create or join one in your browser, then sign in again.'}
    </Door>
  )
}

function Door(props: Omit<FrameProps, 'at' | 'steps'>) {
  useJoined([])
  return (
    <>
      <Frame {...props} />
      <Build />
    </>
  )
}

const USUAL = 'https://api.nexus.inc'

/** Which build this is, and which Gateway a sign-in goes to when it is not the usual one: the person must see that. */
function Build() {
  const gateway = useAccount((s) => s.gateway)
  const version = useQuery({ queryKey: ['app-info'], queryFn: () => call('app.info'), staleTime: Infinity, enabled: platform().has.signIn }).data?.version
  const elsewhere = gateway && gateway.replace(/\/+$/, '') !== USUAL && gateway.replace(/^https?:\/\//, '')
  if (!elsewhere && !version) return null
  return (
    <Corner>
      <span className="truncate">{[elsewhere, version].filter(Boolean).join(' · ')}</span>
    </Corner>
  )
}

function InBrowser({ device: { userCode, url, expiresAt }, cancel }: { device: DeviceCode; cancel(): void }) {
  const [copied, setCopied] = useState<'code' | 'link'>()
  const copy = (what: 'code' | 'link') => void navigator.clipboard.writeText((what === 'code' && userCode) || url).then(() => setCopied(what), failed("Couldn't copy"))
  // The bar runs down by itself: one animation, from where the time stands when it is first drawn.
  const [left] = useState(() => Math.max(0, expiresAt - Date.now()))
  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(undefined), 2_000)
    return () => clearTimeout(timer)
  }, [copied])
  return (
    <Door
      key="code"
      waits
      title={userCode ? 'Paste this code in your browser' : 'Finish in your browser'}
      back={{ label: 'Cancel', run: cancel }}
      body={
        <>
          {userCode && (
            <div className="overflow-hidden rounded-md bg-well text-center">
              <output className="selectable block px-6 py-4 font-mono text-xl tracking-[0.2em] text-foreground">{userCode}</output>
              <RunDown ms={left} />
            </div>
          )}
          <div className={cn('flex flex-wrap items-center gap-1.5 px-1', !userCode && 'justify-center')}>
            {userCode && (
              <Button size="sm" icon={Copy} className="mr-auto" onClick={() => copy('code')}>
                <Swap of={copied === 'code'}>{copied === 'code' ? 'Copied' : 'Copy code'}</Swap>
              </Button>
            )}
            <Button size="sm" icon={ExternalLink} onClick={() => void call('app.openExternal', { url })}>
              {userCode ? 'Open browser' : 'Open again'}
            </Button>
            <Button size="sm" icon={Link} onClick={() => copy('link')}>
              <Swap of={copied === 'link'}>{copied === 'link' ? 'Copied' : 'Copy link'}</Swap>
            </Button>
          </div>
        </>
      }
    />
  )
}

function Key({ back }: { back(): void }) {
  const [key, setKey] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()
  const submit = async () => {
    setBusy(true)
    setError(undefined)
    try {
      await signInWithKey(key.trim())
    } catch (refused) {
      setError(plain(refused).message)
      setBusy(false)
    }
  }
  return (
    <Door
      key="key"
      title="Sign in with an API key"
      error={error}
      back={{ label: 'Use your browser instead', run: back }}
      next={{ label: busy ? 'Checking the key…' : 'Sign in', busy, disabled: !key.trim(), run: () => void submit() }}
      body={
        <FieldLabel label="API key">
          <Input type="password" autoComplete="off" spellCheck={false} value={key} aria-invalid={!!error} onChange={(event) => setKey(event.target.value)} />
        </FieldLabel>
      }
    >
      Paste a personal API key, made on Nexus on the web under Settings › API keys. It&apos;s stored with this computer&apos;s other passwords.
    </Door>
  )
}
