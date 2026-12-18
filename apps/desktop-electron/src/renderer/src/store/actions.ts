import { addDelta, addEvents, failLoading, getState, navigate, setState, startLoading, upsertThreads } from './app'
import type { AgentInfo, AuthState, CloudSession, Delta, LocalView, Project, Source, StoredEvent, ThreadSummary } from '@/lib/types'
import { threadKey } from '@/lib/types'
import { contiguousSeq } from '@/lib/seq'

// Everything that talks to the host process. Views call these; pushes update the store.

const nexus = () => window.nexus

/** A `wb_*` call on the local service or a cloud machine. */
export function wb<T = unknown>(source: Source, call: string, args: unknown = null): Promise<T> {
  return source === 'local' ? nexus().call<T>('local.call', { call, args }) : nexus().call<T>('cloud.call', { machine: source, call, args })
}

export async function boot() {
  const n = nexus()
  n.on('auth', (s: AuthState) => {
    setState({ auth: s, device: s.status === 'signed-in' ? null : getState().device })
    if (s.status === 'signed-in') void refreshCloud()
  })
  n.on('auth:device', (d) => setState({ device: d }))
  n.on('local', (v: LocalView) => {
    const was = getState().local.state
    setState({ local: v })
    if (v.state === 'ready' && was !== 'ready') void localReady()
  })
  n.on('wb', ({ source, event, payload }: { source: Source; event: string; payload: any }) => onPush(source, event, payload))
  n.on('cloud:link', ({ machine, status }: { machine: string; status: { state: string } }) => {
    const was = getState().cloudLinks[machine]
    setState((s) => ({ cloudLinks: { ...s.cloudLinks, [machine]: status.state } }))
    if (status.state === 'ready' && was !== 'ready') void machineReady(machine)
  })
  n.on('cloud:session', (s: CloudSession) => {
    setState((st) => ({ cloud: [s, ...st.cloud.filter((c) => c.id !== s.id)] }))
    if (getState().pendingCloud === s.id && s.threadId && s.machine) {
      setState({ pendingCloud: null })
      void openThread(s.machine.id, s.threadId)
    }
  })
  n.onConnected(async () => {
    const st = await n.call<{ auth: AuthState; local: LocalView; localOnly: boolean }>('app.state')
    setState({ auth: st.auth, local: st.local, localOnly: st.localOnly })
    if (st.local.state === 'ready') void localReady()
    if (st.auth.status === 'signed-in') void refreshCloud()
  })
}

function onPush(source: Source, event: string, payload: any) {
  switch (event) {
    case 'wb:thread':
      upsertThreads(source, [payload as ThreadSummary])
      break
    case 'wb:projects':
      if (source === 'local') setState({ projects: payload as Project[] })
      break
    case 'wb:event': {
      const e = payload as StoredEvent
      addEvents(threadKey(source, e.threadId), [e], false)
      break
    }
    case 'wb:delta': {
      const d = payload as Delta
      addDelta(threadKey(source, d.threadId), d)
      break
    }
  }
}

async function localReady() {
  // The overview waits for every agent's model discovery, which can take many seconds on a cold service. Sessions
  // come from the store alone, so draw them first.
  void wb<ThreadSummary[]>('local', 'wb_threads').then((list) => upsertThreads('local', list, true), () => {})
  try {
    const o = await wb<{ projects: Project[]; threads: ThreadSummary[]; agents?: AgentInfo[] }>('local', 'wb_overview')
    setState({ projects: o.projects })
    upsertThreads('local', o.threads, true)
    if (o.agents?.length) setState({ agents: o.agents })
    void wb<AgentInfo[]>('local', 'wb_agent_models').then((agents) => setState({ agents }), () => {})
  } catch (e) {
    console.warn('overview', e)
  }
  await catchUp('local')
}

async function machineReady(machine: string) {
  void wb<ThreadSummary[]>(machine, 'wb_threads').then((list) => upsertThreads(machine, list, true), () => {})
  await catchUp(machine)
}

/** After a reconnect: read every open session's events after the last seq this window has. */
async function catchUp(source: Source) {
  const { data } = getState()
  await Promise.all(
    Object.entries(data)
      .filter(([key]) => key.startsWith(`${source}|`))
      .map(async ([key, d]) => {
        const id = key.slice(source.length + 1)
        try {
          addEvents(key, await wb<StoredEvent[]>(source, 'wb_thread_events', { threadId: id, afterSeq: contiguousSeq(d.events) }))
        } catch {}
      }),
  )
}

export async function refreshCloud() {
  try {
    setState({ cloud: await nexus().call<CloudSession[]>('cloud.sessions') })
  } catch (e) {
    console.warn('cloud sessions', e)
  }
}

export async function openThread(source: Source, id: string) {
  navigate({ kind: 'thread', source, id })
  const key = threadKey(source, id)
  if (getState().data[key]) return
  startLoading(key)
  if (source === 'local') {
    try {
      const page = await wb<{ events: StoredEvent[]; carried?: StoredEvent[] }>('local', 'wb_thread_page', { threadId: id, limit: 400 })
      addEvents(key, [...(page.carried ?? []), ...page.events])
    } catch (e) {
      failLoading(key, (e as Error).message)
    }
    return
  }
  // Cloud: draw Gateway's copy at once (no wake needed), then connect to the machine for live updates.
  try {
    addEvents(key, await nexus().call<StoredEvent[]>('cloud.history', { machine: source, thread: id }), false)
  } catch {}
  try {
    await nexus().call('cloud.connect', { machine: source })
    const page = await wb<{ events: StoredEvent[] }>(source, 'wb_thread_page', { threadId: id, limit: 400 })
    addEvents(key, page.events)
  } catch (e) {
    failLoading(key, (e as Error).message)
  }
}

export async function send(source: Source, threadId: string, text: string, queued = false) {
  await wb(source, 'wb_send', { threadId, text, images: [], files: [], queued, messageId: crypto.randomUUID() })
}

export const interrupt = (source: Source, threadId: string) => wb(source, 'wb_interrupt', { threadId })

export const approve = (source: Source, threadId: string, requestId: string, decision: 'allow' | 'allowSession' | 'deny') =>
  wb(source, 'wb_approve', { threadId, requestId, decision })

export const archive = (source: Source, threadId: string) => wb(source, 'wb_thread_update', { threadId, archived: true })

export interface NewSession {
  text: string
  where: 'local' | 'cloud'
  projectId: string | null
  model: string | null
  worktree: boolean
}

/** `subscription` when the agent's own CLI is installed here, else Nexus pays (HOST-PROTOCOL.md section 15.4). */
function via(agent: string) {
  const info = getState().agents.find((a) => a.agent === agent)
  return info?.path ? 'subscription' : 'nexus'
}

export async function createSession(n: NewSession) {
  if (n.where === 'cloud') {
    const project = getState().projects.find((p) => p.id === n.projectId)
    const s = await nexus().call<CloudSession>('cloud.start', { prompt: n.text, agent: 'claude', model: n.model, projectPath: project?.path ?? null })
    setState((st) => ({ cloud: [s, ...st.cloud.filter((c) => c.id !== s.id)], pendingCloud: s.id }))
    if (s.threadId && s.machine) void openThread(s.machine.id, s.threadId)
    return
  }
  let projectId = n.projectId
  if (!projectId) projectId = (await wb<Project>('local', 'wb_project_default')).id
  const t = await wb<ThreadSummary>('local', 'wb_thread_create', {
    requestId: crypto.randomUUID(),
    projectId,
    agent: 'claude',
    model: n.model,
    permissionMode: 'auto',
    effort: null,
    via: via('claude'),
    text: n.text,
    images: [],
    worktree: n.worktree ? {} : null,
  })
  upsertThreads('local', [t])
  await openThread('local', t.id)
}

export async function addProject() {
  const path = await nexus().pickFolder()
  if (!path) return null
  const p = await wb<Project>('local', 'wb_project_add', { path })
  setState((s) => ({ projects: [...s.projects.filter((x) => x.id !== p.id), p] }))
  return p
}

export const signIn = () => nexus().call('auth.signIn')
export const cancelSignIn = () => nexus().call('auth.cancel')
export const signOut = () => nexus().call('auth.signOut')
export const retryLocal = () => nexus().call('local.retry')
