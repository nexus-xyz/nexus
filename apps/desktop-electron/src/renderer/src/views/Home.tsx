import { useEffect, useMemo, useState } from 'react'
import { ChevronDown, Cloud, Folder, GitBranch, Laptop } from 'lucide-react'
import { setState, useApp } from '@/store/app'
import { addProject, createSession, openThread } from '@/store/actions'
import { Composer } from '@/components/Composer'
import { Menu, useMenu, type MenuItem } from '@/components/Menu'
import { StatusMark } from '@/components/StatusMark'
import { age, statusWord } from '@/lib/format'
import { LocalBanner } from './LocalBanner'
import mark from '../../assets/app-mark.svg'

// The new-session screen (new_code.rs): the mark, "What should we build?", the composer, the context chips, and
// the recents card.

const LAST = 'nexus.newSession'

export function Home() {
  const projects = useApp((s) => s.projects)
  const agents = useApp((s) => s.agents)
  const auth = useApp((s) => s.auth)
  const local = useApp((s) => s.local)
  const newProject = useApp((s) => s.newProject)
  const last = useMemo(() => {
    try {
      return JSON.parse(localStorage.getItem(LAST) ?? '{}') as { project?: string; where?: 'local' | 'cloud'; model?: string | null; worktree?: boolean }
    } catch {
      return {}
    }
  }, [])
  const [projectId, setProjectId] = useState<string | null>(newProject ?? last.project ?? null)
  const [where, setWhere] = useState<'local' | 'cloud'>(last.where ?? 'local')
  const [model, setModel] = useState<string | null>(last.model ?? null)
  const [worktree, setWorktree] = useState(last.worktree ?? true)

  useEffect(() => {
    if (newProject) {
      setProjectId(newProject)
      setState({ newProject: null })
    }
  }, [newProject])

  const project = projects.find((p) => p.id === projectId) ?? projects.find((p) => !p.archived) ?? null
  const claude = agents.find((a) => a.agent === 'claude')
  const models = claude?.models ?? []
  const modelName = models.find((m) => m.id === model)?.name ?? 'Default'
  const cloudOk = auth.status === 'signed-in'
  const localOk = local.state === 'ready'

  useEffect(() => {
    try {
      localStorage.setItem(LAST, JSON.stringify({ project: project?.id, where, model, worktree }))
    } catch {}
  }, [project?.id, where, model, worktree])

  const projectMenu = useMenu()
  const whereMenu = useMenu()
  const modelMenu = useMenu()
  const treeMenu = useMenu()

  const chip = 'hover-fill flex h-7 items-center gap-1.5 rounded-control px-2 text-sm text-secondary'

  return (
    <div className="scroll-y flex h-full flex-col items-center">
      <div className="flex w-full max-w-[768px] flex-1 flex-col justify-center px-6 py-12">
        <div className="arrive flex flex-col items-center" style={{ ['--rise' as string]: '6px' }}>
          <img src={mark} alt="" className="size-8 opacity-90" draggable={false} />
          <h1 className="mt-2 mb-6 text-title font-normal text-foreground">What should we build?</h1>
        </div>
        <Composer
          autoFocus
          minRows={2}
          placeholder="Build anything, / for skills, @ for context"
          disabled={where === 'local' ? !localOk : !cloudOk}
          onSend={async (text) => createSession({ text, where, projectId: project?.id ?? null, model, worktree })}
          toolbar={
            <div className="ml-auto">
              <button onClick={modelMenu.open} className={chip}>
                <span className="text-foreground">{claude ? 'Claude Code' : 'Claude'}</span>
                <span className="text-muted">{modelName}</span>
                <ChevronDown size={14} className="text-icon" />
              </button>
            </div>
          }
        />
        <div className="mt-2 flex flex-wrap items-center gap-1 px-1">
          <button onClick={projectMenu.open} className={chip}>
            <Folder size={14} className="text-icon" />
            {project?.name ?? 'Choose a project'}
            <ChevronDown size={14} className="text-icon" />
          </button>
          <button onClick={whereMenu.open} className={chip}>
            {where === 'local' ? <Laptop size={14} className="text-icon" /> : <Cloud size={14} className="text-icon" />}
            {where === 'local' ? 'This computer' : 'Cloud machine'}
            <ChevronDown size={14} className="text-icon" />
          </button>
          {where === 'local' && (
            <button onClick={treeMenu.open} className={chip}>
              <GitBranch size={14} className="text-icon" />
              {worktree ? `New worktree from ${project?.branch ?? 'main'}` : 'Work in the project folder'}
              <ChevronDown size={14} className="text-icon" />
            </button>
          )}
        </div>
        {where === 'local' && <LocalBanner />}
        <Recents />
      </div>
      {projectMenu.anchor && (
        <Menu
          anchor={projectMenu.anchor}
          onClose={projectMenu.close}
          items={[
            ...projects.filter((p) => !p.archived).map((p): MenuItem => ({ label: p.name, hint: p.branch ?? undefined, checked: p.id === project?.id, onSelect: () => setProjectId(p.id) })),
            { divider: true },
            { label: 'Open a folder…', onSelect: () => void addProject().then((p) => p && setProjectId(p.id)) },
          ]}
        />
      )}
      {whereMenu.anchor && (
        <Menu
          anchor={whereMenu.anchor}
          onClose={whereMenu.close}
          items={[
            { label: 'This computer', hint: localOk ? undefined : 'Not connected', checked: where === 'local', onSelect: () => setWhere('local') },
            { label: 'Cloud machine', hint: cloudOk ? undefined : 'Sign in first', disabled: !cloudOk, checked: where === 'cloud', onSelect: () => setWhere('cloud') },
          ]}
        />
      )}
      {treeMenu.anchor && (
        <Menu
          anchor={treeMenu.anchor}
          onClose={treeMenu.close}
          items={[
            { label: `New worktree from ${project?.branch ?? 'main'}`, checked: worktree, onSelect: () => setWorktree(true) },
            { label: 'Work in the project folder', checked: !worktree, onSelect: () => setWorktree(false) },
          ]}
        />
      )}
      {modelMenu.anchor && (
        <Menu
          anchor={modelMenu.anchor}
          onClose={modelMenu.close}
          align="end"
          items={[
            { section: 'Claude Code' },
            { label: 'Default', checked: model === null, onSelect: () => setModel(null) },
            ...models.map((m): MenuItem => ({ label: m.name, checked: m.id === model, onSelect: () => setModel(m.id) })),
          ]}
        />
      )}
    </div>
  )
}

function Recents() {
  const threads = useApp((s) => s.threads)
  const projects = useApp((s) => s.projects)
  const recent = Object.values(threads)
    .filter((t) => !t.archived && !t.parentThreadId)
    .sort((a, b) => (b.actedAt ?? b.updatedAt ?? 0) - (a.actedAt ?? a.updatedAt ?? 0))
    .slice(0, 5)
  if (!recent.length) return null
  return (
    <div className="arrive mt-9 flex flex-col">
      <div className="flex h-7 items-center px-2 text-xs text-muted">Pick up where you left off</div>
      {recent.map((t) => {
        const word = statusWord(t.status)
        const project = projects.find((p) => p.id === t.projectId)
        return (
          <button key={`${t.source}${t.id}`} onClick={() => void openThread(t.source, t.id)} className="hover-fill flex h-row items-center gap-2 rounded-control px-2 text-left text-sm text-foreground">
            <StatusMark status={t.status} />
            <span className="truncate">{t.name || t.title}</span>
            <span className="truncate text-xs text-muted">
              {[project?.name ?? (t.source === 'local' ? null : 'Cloud'), 'Claude Code'].filter(Boolean).join(' · ')}
            </span>
            <span className="font-hint ml-auto shrink-0 text-2xs text-faint">{word ?? age(t.actedAt ?? t.updatedAt)}</span>
          </button>
        )
      })}
    </div>
  )
}
