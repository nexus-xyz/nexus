// What main knows of the sessions, also while no window is open: for notifications, the tray, the badge and keeping the
// computer awake. The host process sends it.

export interface SessionNews {
  id: string
  title: string
  /** The project's name. */
  project: string | null
  server: 'local' | 'cloud' | 'nexus'
  /** A session that another one started. */
  child: boolean
  archived: boolean
  busy: boolean
  failed: boolean
  /** Why it failed, where the agent said it. */
  error: string | null
  /** A person stopped its last turn. */
  stopped: boolean
  /** What waits on the person, the first one first. */
  prompts: { id: string; summary: string; kind?: 'approval' | 'question' | 'plan'; allow?: boolean }[]
  /** The agent and its model, for people: `Claude Code · claude-opus-5`. */
  by?: string | null
  waiting: number
  /** Something waits, and what it is comes in a moment. */
  settling: boolean
  /** When a person last did something with it, in ms since 1970. */
  actedAt: number
}

export interface News {
  /**
   * Of each server, whether its whole list is here. False while it starts, starts again or is away: then a session of
   * it that is missing is not deleted, and one that comes is not new.
   */
  loaded: Record<SessionNews['server'], boolean>
  sessions: SessionNews[]
}
