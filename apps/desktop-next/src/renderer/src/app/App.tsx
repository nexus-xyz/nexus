import { QueryClientProvider } from '@tanstack/react-query'
import { type ComponentProps, lazy, type ReactNode, Suspense, useEffect, useState } from 'react'
import { useShown } from '@/features/agent-window'
import { Onboarding, useStep } from '@/features/onboarding'
import { Away, NoOrganization, SignIn } from '@/features/sign-in'
import { useAccount, useStanding } from '@/models/account'
import { dismissNotice, useNotices } from '@/models/notices'
import { part, preloadParts, whole } from '@/models/registry'
import { lastWasMove, usePerson, useScopeEpoch } from '@/models/scope'
import { useNavigation } from '@/models/navigation'
import { surface } from '@/models/surface'
import { queryClient } from '@/services/query'
import { call } from '@/services/platform'
import { setPictures, TooltipProvider } from '@/ui'
import type { Toaster as ToasterType } from '@/ui/Toast'
import { useKeymap } from './keymap'
import { OverlayHost } from './OverlayHost'
import { Broken } from './Broken'
import { Shell } from './Shell'

// Here when the app is idle: nothing has a notice to show before that, or it shows a moment later.
const Toaster = part<ComponentProps<typeof ToasterType>>(() => import('@/ui/Toast').then((m) => m.Toaster))
// An agent's interface change on show: it comes with the first one.
const InterfacePreview = part(() => import('@/features/agent-window/InterfacePreview').then((m) => m.InterfacePreview))
const Stage = whole(part<{ children: ReactNode }>(() => import('@/features/stage').then((m) => m.Stage)))
const AskNexus = lazy(() => import('@/features/ask').then((m) => ({ default: m.AskNexus })))
// It is a lazy one itself, and React draws no lazy one whose content is another.
const BrowserWindow = lazy(() => import('@/features/browser').then(({ BrowserWindow }) => ({ default: () => <BrowserWindow /> })))

setPictures((url) => call('app.picture', { url }))

export function App() {
  const notices = useNotices()
  const previewing = useShown((state) => !!state.shown)
  // From the first notice on: the last one leaves by itself.
  const [noticed, setNoticed] = useState(false)
  if (notices.length > 0 && !noticed) setNoticed(true)
  useEffect(() => {
    const idle = requestIdleCallback(
      () => {
        void preloadParts()
        if (surface === 'app') void import('@/ui/highlighter').then((m) => m.warmHighlighter())
      },
      { timeout: 3_000 },
    )
    return () => cancelIdleCallback(idle)
  }, [])
  return (
    <Broken>
      <QueryClientProvider client={queryClient}>
        <TooltipProvider>
          <Main />
          <OverlayHost />
          <Suspense>{noticed && <Toaster items={notices} onDismiss={dismissNotice} />}</Suspense>
          <Suspense>{previewing && <InterfacePreview />}</Suspense>
        </TooltipProvider>
      </QueryClientProvider>
    </Broken>
  )
}

function Main() {
  const standing = useStanding()
  const away = useAccount((s) => s.auth.status === 'checking' && !!s.auth.away)
  const noOrg = useAccount((s) => s.auth.status === 'signed-in' && !!s.auth.account.noOrg)
  const drawing = useDrawing()
  const step = useStep()
  const out = standing === 'out' || standing === 'expired' || standing === 'no-access'
  // For tests and `npm run perf`: from here on the person can use the window.
  const ready = standing !== 'checking'
  useEffect(() => {
    if (!ready || document.documentElement.dataset.ready !== undefined) return
    performance.mark('usable')
    document.documentElement.dataset.ready = ''
  }, [ready])
  if (surface !== 'app') return <Suspense>{surface === 'panel' ? <AskNexus /> : <BrowserWindow />}</Suspense>
  // `checking` shows the shell at once: the lists fill in when the answer is there.
  return (
    <>
      <Keymap />
      {out || away || noOrg || step ? (
        // One stage for all of it, so that a sign-in goes on into the first step.
        <Suspense>
          <Stage>
            <Suspense>{away ? <Away /> : out ? <SignIn /> : noOrg ? <NoOrganization /> : <Onboarding step={step!} />}</Suspense>
          </Stage>
        </Suspense>
      ) : (
        <Shell key={drawing} />
      )}
    </>
  )
}

/**
 * Another person or organization gets a new shell, with nothing in it of the one before. When the app only learns whose
 * the window is, the shell that is there goes on: to draw all of it a second time took as long as the first.
 * That is for New session and a session, which wait for the lists. Another view may have asked for what only a known person gets.
 */
function useDrawing(): string {
  const epoch = useScopeEpoch()
  const person = usePerson()
  const [at, setAt] = useState({ epoch, person, drawing: 0 })
  if (at.epoch === epoch) return `${at.drawing}`
  const { name } = useNavigation.getState().route
  // The same person in another organization keeps the shell: only the views change, so nothing flashes.
  const keeps = lastWasMove() || (at.person === person && (name === 'home' || name === 'session'))
  const drawing = keeps ? at.drawing : at.drawing + 1
  setAt({ epoch, person, drawing })
  return `${drawing}`
}

/** The app's shortcuts. Ask Nexus and the Browser's own window have their few keys themselves. */
function Keymap() {
  useKeymap()
  return null
}
