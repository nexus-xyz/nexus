// Wire shapes from the workbench host (docs/HOST-PROTOCOL.md sections 9 and 10). Only the fields the app reads.

export type ThreadStatus = 'idle' | 'starting' | 'running' | 'approval' | 'interrupted' | 'error'

export interface Project {
  id: string
  name: string
  path: string
  branch?: string | null
  pinned?: boolean
  archived?: boolean
}

export interface ThreadSummary {
  id: string
  projectId: string
  title: string
  name?: string
  agent: string
  model: string | null
  status: ThreadStatus
  costUsd?: number
  createdAt?: number
  updatedAt?: number
  actedAt?: number
  archived?: boolean
  pinned?: boolean
  parentThreadId?: string | null
  worktree?: { path: string; branch: string; base?: string; removed?: boolean } | null
}

export type WbEvent =
  | { kind: 'user'; text: string; images?: unknown[]; from?: { kind: string; title?: string } }
  | { kind: 'text'; id: string; text: string; parent: string | null }
  | { kind: 'thinking'; id: string; text: string; parent: string | null }
  | { kind: 'tool'; id: string; name: string; input: any; parent: string | null }
  | { kind: 'toolResult'; id: string; output: string; isError: boolean; truncated?: boolean; parent?: string | null }
  | { kind: 'approval'; requestId: string; toolUseId?: string; tool: string; input: any; description?: string; suggestions?: unknown[]; parent?: string | null }
  | { kind: 'approvalResolved'; requestId: string; decision: string; message?: string | null }
  | { kind: 'turnStart'; turnId: string }
  | { kind: 'turnEnd'; turnId: string; status: 'completed' | 'interrupted' | 'error'; costUsd?: number; durationMs?: number; error?: string | null }
  | { kind: 'notice'; text: string; noticeKind?: string }
  | { kind: 'error'; text: string; detail?: string }
  | { kind: string; [key: string]: any }

export interface StoredEvent {
  threadId: string
  seq: number
  at: number
  event: WbEvent
}

export interface Delta {
  threadId: string
  id: string
  text: string
  parent: string | null
  offset?: number
}

export interface Model {
  id: string
  name: string
  efforts?: string[]
}

export interface AgentInfo {
  agent: string
  path: string | null
  version: string | null
  models?: Model[]
  problem?: string
}

export interface CloudSession {
  id: string
  state: string
  title: string | null
  error: string | null
  repo: string | null
  agent: string | null
  threadId: string | null
  machine: { id: string; state?: string } | null
  createdAt?: number
}

export type Account = { gateway: string; org: string | null; orgName: string | null; userName: string | null; email: string | null; avatar: string | null }
export type AuthState = { status: 'signed-out' } | { status: 'checking' } | { status: 'signed-in'; account: Account }

export type LocalView = { state: string; error: string | null; host: { version: string; machine: string } | null }

/** Where a session runs: the local service, or a cloud machine's id. */
export type Source = 'local' | string
export const threadKey = (source: Source, id: string) => `${source}|${id}`
