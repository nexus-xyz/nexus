import { useState } from 'react'
import { useApp } from '@/store/app'
import { cancelSignIn, signIn } from '@/store/actions'
import wordmark from '../../assets/nexus-wordmark.svg'

// Device sign-in (crates/nexus-client/src/device.rs): the browser opens, the person confirms the code there.

export function SignIn() {
  const device = useApp((s) => s.device)
  const [error, setError] = useState<string | null>(null)
  const [waiting, setWaiting] = useState(false)

  async function start() {
    setError(null)
    setWaiting(true)
    try {
      await signIn()
    } catch (e) {
      const m = (e as Error).message
      if (!/cancel/i.test(m)) setError(m)
    } finally {
      setWaiting(false)
    }
  }

  return (
    <div className="drag flex h-full flex-col items-center justify-center bg-ground px-6">
      <div className="arrive flex w-full max-w-[360px] flex-col items-center text-center">
        <img src={wordmark} alt="Nexus" className="h-6 opacity-90 dark:invert" draggable={false} />
        <h1 className="mt-6 text-title text-foreground">Sign in to Nexus</h1>
        <p className="mt-2 text-sm text-muted">Your sessions, projects and cloud machines follow your account.</p>
        {waiting && device ? (
          <div className="arrive mt-8 flex w-full flex-col items-center gap-3">
            <div className="text-xs text-muted">Confirm this code in your browser</div>
            <div className="selectable rounded-card bg-well px-5 py-3 font-mono text-[22px] tracking-[0.2em] text-foreground">{device.userCode}</div>
            <div className="flex gap-2">
              <button onClick={() => void window.nexus.openExternal(device.url)} className="hover-fill h-7 rounded-control px-3 text-sm font-medium text-foreground">
                Open the page again
              </button>
              <button onClick={() => void cancelSignIn()} className="hover-fill h-7 rounded-control px-3 text-sm text-muted">
                Cancel
              </button>
            </div>
          </div>
        ) : (
          <button disabled={waiting} onClick={() => void start()} className="mt-8 h-9 rounded-control bg-primary px-5 text-sm font-medium text-primary-foreground hover:opacity-90 active:opacity-80 disabled:opacity-50">
            {waiting ? 'Opening your browser…' : 'Sign in with your browser'}
          </button>
        )}
        {error && <p className="mt-4 text-sm text-destructive">{error}</p>}
      </div>
    </div>
  )
}
