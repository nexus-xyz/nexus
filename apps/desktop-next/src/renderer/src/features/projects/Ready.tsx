import { useQuery } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import type { GatewayProject } from '@shared/rest/projects'
import { CardTitle, Status } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { age } from '@/lib/format'
import { Skeleton } from '@/ui'
import { setupWords } from './words'

type Tone = 'good' | 'waiting' | 'bad' | 'quiet'
const TONES = { success: 'good', info: 'waiting', danger: 'bad', neutral: 'quiet' } as const

/** One fact of the project, as a tile that opens its page. Undefined `value`: it is still being read. */
export function Tile({ name, tone, value, detail, onOpen }: { name: string; tone: Tone; value?: string; detail?: ReactNode; onOpen(): void }) {
  return (
    <button type="button" onClick={onOpen} className="transition-state flex min-h-24 flex-col items-start gap-1 rounded-md bg-card p-4 text-left ring-1 shadow-sm ring-ring-panel hover:bg-hover focus-visible:ring-2 focus-visible:ring-ring">
      <Status tone={tone}>{name}</Status>
      {value === undefined ? <Skeleton width="60%" /> : <span className="text-base text-foreground">{value}</span>}
      {detail && <span className="text-hint text-pretty text-muted-foreground">{detail}</span>}
    </button>
  )
}

/** Whether a new session finds what it needs: the project's setup, secrets and instructions, each a click from its page. */
export function Ready({ project, children }: { project: GatewayProject; children?: ReactNode }) {
  const id = project.id
  const open = (tab: string) => navigate('project', { project: id, tab })
  const setupQuery = useQuery({ queryKey: ['project-setup', id], queryFn: () => call('projects.setup', { project: id }), retry: false })
  const secretsQuery = useQuery({ queryKey: ['project-secrets', id], queryFn: () => call('projects.secrets', { project: id }), retry: false })
  const instructions = useQuery({ queryKey: ['project-instructions', id], queryFn: () => call('projects.instructions', { project: id }), retry: false })
  const setup = setupQuery.data
  const secrets = secretsQuery.data
  const checked = setup?.checkedAt === undefined ? '' : age(setup.checkedAt, now())
  const words = setup && setupWords(setup, '')
  const text = instructions.data?.text.trim()
  const failed = "Couldn't load"
  return (
    <section aria-label="Ready for new sessions" className="mt-8 mb-5">
      <CardTitle className="mb-2.5">Ready for new sessions</CardTitle>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-3">
        <Tile
          name="Setup"
          tone={words ? TONES[words.tone] : 'quiet'}
          value={setupQuery.isError ? failed : words?.label}
          detail={setup && [setup.version ? `Version ${setup.version}` : 'The Nexus default', checked && (checked === 'now' ? 'checked just now' : `checked ${checked} ago`)].filter(Boolean).join(' · ')}
          onOpen={() => open('setup')}
        />
        <Tile name="Secrets" tone={secrets?.length ? 'good' : 'quiet'} value={secretsQuery.isError ? failed : secrets && (secrets.length === 1 ? '1 secret' : `${secrets.length} secrets`)} detail="Cloud sessions get them as environment variables" onOpen={() => open('secrets')} />
        {instructions.data !== null && (
          <Tile name="Instructions" tone={text ? 'good' : 'quiet'} value={instructions.isError ? failed : instructions.data ? (text ? 'Written' : 'Not written') : undefined} detail={text ? 'Every session reads them first' : "Agents start without this project's context"} onOpen={() => open('instructions')} />
        )}
        {children}
      </div>
    </section>
  )
}
