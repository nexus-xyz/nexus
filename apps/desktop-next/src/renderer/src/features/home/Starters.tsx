import { useQuery } from '@tanstack/react-query'
import { X } from 'lucide-react'
import { Suspense, useState } from 'react'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { part } from '@/models/registry'
import { useLists } from '@/models/sessions'
import { readJson, writeJson } from '@/services/persist'
import { call, platform } from '@/services/platform'
import { IconButton } from '@/ui'

const Examples = part(() => import('./Examples').then((m) => m.Examples))

/** For someone with no session yet: three things to try. A press fills the message box. */
export function Starters({ inProject }: { inProject: boolean }) {
  // Archived ones count too. Every list that is to come is in first: rows that show and go again would be a jump.
  const none = useLists((s) => s.sessions.size === 0 && !s.unsure && (s.loaded.cloud || !!s.failed.cloud) && (!platform().has.localEngine || s.loaded.local || !!s.failed.local))
  if (!none) return null
  return (
    <Suspense>
      <Examples inProject={inProject} />
    </Suspense>
  )
}

const HIDDEN = 'home.plan-hint.hidden'
const SEEN = 'home.plan-hint.starts'
/** After this many started sessions the person has read it. */
const ENOUGH = 3
const readSeen = () => readJson<number>(SEEN, 0, (v): v is number => typeof v === 'number')
/** A session started: the line counts how often it was there. */
export const countStart = () => void (readSeen() < ENOUGH && writeJson(SEEN, readSeen() + 1))

/** Plans are allowed and none pays yet: says that the person's own plan can. */
export function PlanHint() {
  const access = useAccess()
  const [hidden, setHidden] = useState(() => readJson<boolean>(HIDDEN, false, (v): v is boolean => typeof v === 'boolean') || readSeen() >= ENOUGH)
  const data = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), enabled: access.signedIn && !hidden, retry: false }).data
  if (hidden || !data?.plansAllowed || data.agents.some((one) => one.route === 'subscription')) return null
  return (
    <div className="mt-3 flex min-h-5 flex-wrap items-center justify-center gap-x-1.5 gap-y-1 px-3 text-center text-sm text-muted-foreground">
      {/* As in today's app (start_hints.rs) and at nexus.inc/docs/pricing: "Your own plans and keys cost nothing extra." */}
      <span>Use your Claude or ChatGPT plan at no extra cost</span>
      <span aria-hidden className="text-faint max-sm:hidden">
        ·
      </span>
      <span className="flex items-center gap-1.5">
        <button type="button" onClick={() => navigate('settings', { section: 'agents' })} className="transition-state shrink-0 rounded-xs text-foreground hover:underline">
          Connect a plan
        </button>
        <IconButton
          size="sm"
          icon={X}
          label="Don't show again"
          onClick={() => {
            writeJson(HIDDEN, true)
            setHidden(true)
          }}
        />
      </span>
    </div>
  )
}
