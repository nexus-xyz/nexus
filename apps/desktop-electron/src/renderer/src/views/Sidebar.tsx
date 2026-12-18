import { useMemo, useState } from 'react'
import { ChevronsUpDown, Cloud, Folder, FolderPlus, Plus, Settings, SquarePen } from 'lucide-react'
import { navigate, setState, useApp } from '@/store/app'
import { addProject, openThread, refreshCloud, signOut } from '@/store/actions'
import { StatusMark } from '@/components/StatusMark'
import { Menu, useMenu, type MenuItem } from '@/components/Menu'
import { age, initials, modKey, statusWord } from '@/lib/format'
import type { CloudSession, Project, ThreadSummary } from '@/lib/types'
import { threadKey } from '@/lib/types'

// The floating sidebar card (app/workspace/sidebar.rs): org row, places, projects with their sessions, cloud
// sessions, and the person row.

type Row = ThreadSummary & { source: string }

export function Sidebar() {
  const projects = useApp((s) => s.projects)
  const threads = useApp((s) => s.threads)
  const cloud = useApp((s) => s.cloud)
  const route = useApp((s) => s.route)
  const auth = useApp((s) => s.auth)
  const [scrolled, setScrolled] = useState(false)

  const byProject = useMemo(() => {
    const map = new Map<string, Row[]>()
    for (const t of Object.values(threads)) {
      if (t.source !== 'local' || t.archived || t.parentThreadId) continue
      const list = map.get(t.projectId) ?? []
      list.push(t)
      map.set(t.projectId, list)
    }
    for (const list of map.values()) list.sort((a, b) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0) || (b.actedAt ?? b.updatedAt ?? 0) - (a.actedAt ?? a.updatedAt ?? 0))
    return map
  }, [threads])

  const visibleProjects = projects
    .filter((p) => !p.archived)
    .sort((a, b) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0) || (latest(byProject.get(b.id)) - latest(byProject.get(a.id))))
  const selected = route.kind === 'thread' ? threadKey(route.source, route.id) : null

  return (
    <div className="flex h-full flex-col">
      <OrgRow />
      <div className="flex flex-col gap-px px-2">
        <PlaceRow icon={<SquarePen size={16} />} label="New session" hint={`${modKey()} N`} active={route.kind === 'home'} onClick={() => navigate({ kind: 'home' })} />
      </div>

      <div className="mt-4 flex h-7 items-center pr-0.5 pl-4 text-xs text-faint">
        <span className="flex-1">Projects</span>
        <button title="New project" onClick={() => void addProject()} className="hover-fill mr-2 flex size-[22px] items-center justify-center rounded-control text-icon">
          <Plus size={14} />
        </button>
      </div>
      <div className={`scroll-y mt-1.5 min-h-0 flex-1 px-2 pb-2 ${scrolled ? 'border-t border-line' : 'border-t border-transparent'}`} onScroll={(e) => setScrolled(e.currentTarget.scrollTop > 0)}>
        {visibleProjects.length === 0 && (
          <button onClick={() => void addProject()} className="hover-fill flex h-row w-full items-center gap-2 rounded-row px-2 text-row text-secondary">
            <FolderPlus size={16} className="text-icon" />
            Open a folder
          </button>
        )}
        {visibleProjects.map((p) => (
          <ProjectGroup key={p.id} project={p} rows={byProject.get(p.id) ?? []} selected={selected} />
        ))}
        {auth.status === 'signed-in' && <CloudGroup sessions={cloud} selected={selected} />}
      </div>
      <PersonRow />
    </div>
  )
}

const latest = (rows: Row[] | undefined) => rows?.reduce((m, t) => Math.max(m, t.actedAt ?? t.updatedAt ?? 0), 0) ?? 0

function OrgRow() {
  const auth = useApp((s) => s.auth)
  const localOnly = useApp((s) => s.localOnly)
  const name = auth.status === 'signed-in' ? (auth.account.orgName ?? auth.account.org ?? 'Personal') : localOnly ? 'This computer' : 'Nexus'
  return (
    <div className="px-2 pt-1 pb-1.5">
      <div className="flex h-9 items-center gap-2 rounded-row px-2 text-row font-medium text-foreground">
        <span className="flex size-5 items-center justify-center rounded-[5px] bg-hover text-[9px] font-semibold text-secondary">{initials(name)}</span>
        <span className="min-w-0 flex-1 truncate">{name}</span>
        <ChevronsUpDown size={14} className="text-icon" />
      </div>
    </div>
  )
}

function PlaceRow({ icon, label, hint, active, onClick }: { icon: React.ReactNode; label: string; hint?: string; active?: boolean; onClick: () => void }) {
  return (
    <button onClick={onClick} className={`hover-fill flex h-row items-center gap-2 rounded-row px-2 text-left text-row ${active ? 'bg-selected text-foreground' : 'text-secondary'}`}>
      <span className="text-icon">{icon}</span>
      <span className="flex-1">{label}</span>
      {hint && <span className="font-hint text-xs text-faint">{hint}</span>}
    </button>
  )
}

function ProjectGroup({ project, rows, selected }: { project: Project; rows: Row[]; selected: string | null }) {
  const [open, setOpen] = useState(true)
  const [all, setAll] = useState(false)
  const menu = useMenu()
  const shown = all ? rows : rows.slice(0, 8)
  const items: MenuItem[] = [
    { label: `New session in ${project.name}`, onSelect: () => newIn(project.id) },
    { label: 'Show in folder', onSelect: () => void window.nexus.showInFolder(project.path) },
  ]
  return (
    <div className="mt-0.5">
      <div className="group/proj hover-fill flex h-row items-center gap-2 rounded-row pr-1 pl-2 text-row text-foreground" onClick={() => setOpen(!open)}>
        <Folder size={14} className="shrink-0 text-icon" />
        <span className="fade-end min-w-0 flex-1">{project.name}</span>
        <span className="flex items-center gap-0.5 opacity-0 transition-opacity group-hover/proj:opacity-100">
          <button title={`New session in ${project.name}`} onClick={(e) => (e.stopPropagation(), newIn(project.id))} className="hover-fill flex size-[22px] items-center justify-center rounded-control text-icon">
            <Plus size={14} />
          </button>
          <button
            title="More"
            onClick={(e) => {
              e.stopPropagation()
              menu.open(e)
            }}
            className="hover-fill flex size-[22px] items-center justify-center rounded-control text-icon"
          >
            ⋯
          </button>
        </span>
        <span className="font-hint w-4 text-right text-2xs text-faint group-hover/proj:hidden">{rows.length || ''}</span>
      </div>
      {menu.anchor && <Menu anchor={menu.anchor} items={items} onClose={menu.close} />}
      {open && (
        <div className="flex flex-col gap-px">
          {rows.length === 0 && <div className="py-1.5 pl-8 text-xs text-faint">No sessions yet. + starts one here.</div>}
          {shown.map((t) => (
            <ThreadRow key={t.id} t={t} selected={selected === threadKey(t.source, t.id)} />
          ))}
          {rows.length > 8 && (
            <button onClick={() => setAll(!all)} className="hover-fill h-7 rounded-row pl-8 text-left text-xs text-faint">
              {all ? 'Show fewer' : `Show ${rows.length - 8} more`}
            </button>
          )}
        </div>
      )}
    </div>
  )
}

function newIn(projectId: string) {
  setState({ newProject: projectId })
  navigate({ kind: 'home' })
}

function ThreadRow({ t, selected }: { t: Row; selected: boolean }) {
  const word = statusWord(t.status)
  return (
    <button
      onClick={() => void openThread(t.source, t.id)}
      className={`hover-fill flex h-row items-center gap-2 rounded-row pr-2 pl-4 text-left text-row ${selected ? 'bg-selected text-foreground' : 'text-secondary'}`}
    >
      <StatusMark status={t.status} />
      <span className="fade-end min-w-0 flex-1">{t.name || t.title || 'New session'}</span>
      <span className={`font-hint shrink-0 text-2xs ${word ? 'text-muted' : 'text-faint'}`}>{word ?? age(t.actedAt ?? t.updatedAt)}</span>
    </button>
  )
}

function CloudGroup({ sessions, selected }: { sessions: CloudSession[]; selected: string | null }) {
  const [open, setOpen] = useState(true)
  const threads = useApp((s) => s.threads)
  const live = sessions.filter((s) => s.state !== 'stopped')
  return (
    <div className="mt-0.5">
      <div className="hover-fill flex h-row items-center gap-2 rounded-row pr-1 pl-2 text-row text-foreground" onClick={() => (setOpen(!open), void refreshCloud())}>
        <Cloud size={14} className="shrink-0 text-icon" />
        <span className="flex-1">Cloud</span>
        <span className="font-hint w-4 text-right text-2xs text-faint">{live.length || ''}</span>
      </div>
      {open &&
        live.map((s) => {
          const key = s.machine && s.threadId ? threadKey(s.machine.id, s.threadId) : null
          const summary = key ? threads[key] : undefined
          const status = summary?.status ?? (s.state === 'starting' ? 'starting' : s.state === 'failed' ? 'error' : 'idle')
          const word = s.state === 'starting' && !s.threadId ? 'Starting' : statusWord(status)
          return (
            <button
              key={s.id}
              disabled={!key}
              onClick={() => key && void openThread(s.machine!.id, s.threadId!)}
              className={`hover-fill flex h-row w-full items-center gap-2 rounded-row pr-2 pl-4 text-left text-row ${selected === key ? 'bg-selected text-foreground' : 'text-secondary'}`}
            >
              <StatusMark status={status} />
              <span className="fade-end min-w-0 flex-1">{summary?.title || s.title || s.repo || 'Cloud session'}</span>
              <span className="font-hint shrink-0 text-2xs text-faint">{word ?? age(s.createdAt)}</span>
            </button>
          )
        })}
      {open && live.length === 0 && <div className="py-1.5 pl-8 text-xs text-faint">No cloud sessions.</div>}
    </div>
  )
}

function PersonRow() {
  const auth = useApp((s) => s.auth)
  const theme = useApp((s) => s.theme)
  const zoom = useApp((s) => s.zoom)
  const menu = useMenu()
  const name = auth.status === 'signed-in' ? (auth.account.userName ?? auth.account.email ?? 'You') : 'Not signed in'
  const items: MenuItem[] = [
    { section: 'Appearance' },
    ...(['system', 'light', 'dark'] as const).map((t) => ({ label: t[0]!.toUpperCase() + t.slice(1), checked: theme === t, onSelect: () => setState({ theme: t }) })),
    { divider: true },
    { section: 'Text size' },
    { label: 'Bigger', hint: `${modKey()} +`, onSelect: () => setState({ zoom: Math.min(2, +(zoom + 0.1).toFixed(2)) }) },
    { label: 'Smaller', hint: `${modKey()} −`, onSelect: () => setState({ zoom: Math.max(0.5, +(zoom - 0.1).toFixed(2)) }) },
    { label: 'Reset', hint: `${modKey()} 0`, onSelect: () => setState({ zoom: 1 }) },
    { divider: true },
    { label: 'Docs', onSelect: () => void window.nexus.openExternal('https://docs.nexus.inc') },
    ...(auth.status === 'signed-in' ? [{ label: 'Sign out', onSelect: () => void signOut() }] : []),
  ]
  return (
    <div className="flex h-11 items-center px-1.5 pb-1">
      <button onClick={menu.open} className="hover-fill flex h-9 min-w-0 flex-1 items-center gap-2 rounded-row px-1.5 text-left text-row text-foreground">
        {auth.status === 'signed-in' && auth.account.avatar ? (
          <img src={auth.account.avatar} alt="" className="size-6 rounded-full" />
        ) : (
          <span className="flex size-6 items-center justify-center rounded-full bg-hover text-[9px] font-semibold text-secondary">{initials(name)}</span>
        )}
        <span className="min-w-0 flex-1 truncate">{name}</span>
        <Settings size={16} className="text-icon" />
      </button>
      {menu.anchor && <Menu anchor={menu.anchor} items={items} onClose={menu.close} width={288} />}
    </div>
  )
}

