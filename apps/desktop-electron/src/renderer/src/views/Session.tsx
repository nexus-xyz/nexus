import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { Check, ChevronRight, Copy, GitBranch, LoaderCircle, TerminalSquare } from 'lucide-react'
import { useApp } from '@/store/app'
import { approve, interrupt, send } from '@/store/actions'
import { Composer } from '@/components/Composer'
import { Markdown } from '@/components/Markdown'
import { buildRows, nowLine, openApproval, type Row, type ToolRow } from '@/lib/timeline'
import { clock, duration, isBusy } from '@/lib/format'
import { threadKey, type Source } from '@/lib/types'

// One session: the transcript lane (720 + gutters), the permission card, and the composer.

export function Session({ source, id }: { source: Source; id: string }) {
  const key = threadKey(source, id)
  const summary = useApp((s) => s.threads[key])
  const data = useApp((s) => s.data[key])
  const linkState = useApp((s) => (source === 'local' ? s.local.state : s.cloudLinks[source]))
  const rows = useMemo(() => buildRows(data?.events ?? [], Object.values(data?.drafts ?? {})), [data?.events, data?.drafts])
  const busy = isBusy(summary?.status)
  const approval = openApproval(rows)
  const connected = linkState === 'ready'

  return (
    <div className="flex h-full flex-col">
      <header className="drag flex h-head shrink-0 items-center gap-2 pr-[140px] pl-6 text-sm">
        <span className="truncate font-medium text-foreground">{summary?.name || summary?.title || 'Session'}</span>
        <span className="flex-1" />
        {!!summary?.costUsd && <span className="text-xs text-secondary">${summary.costUsd.toFixed(2)}</span>}
        {summary?.worktree?.branch && (
          <span className="flex items-center gap-1 font-mono text-xs text-secondary">
            <GitBranch size={13} />
            {summary.worktree.branch}
          </span>
        )}
        {source !== 'local' && <span className="text-xs text-faint">Cloud{connected ? '' : ' · connecting…'}</span>}
      </header>
      <Transcript rows={rows} loading={!!data?.loading} error={data?.error ?? null} busy={busy} startedAt={summary?.actedAt ?? summary?.updatedAt} onStop={() => void interrupt(source, id)} />
      <div className="mx-auto w-full max-w-[calc(var(--spacing-lane)+var(--spacing-lane-gutters))] shrink-0 px-6 pb-4">
        {approval && <ApprovalCard key={approval.requestId} tool={approval.tool} input={approval.input} description={approval.description} remote={source !== 'local'} onAnswer={(d) => approve(source, id, approval.requestId, d)} />}
        <Composer
          autoFocus
          focusKey={key}
          busy={busy}
          placeholder={busy ? 'Queue a follow-up while this answers' : 'Reply to the agent'}
          onSend={(text, now) => send(source, id, text, busy && !now)}
          onStop={() => void interrupt(source, id)}
        />
      </div>
    </div>
  )
}

function Transcript({ rows, loading, error, busy, startedAt, onStop }: { rows: Row[]; loading: boolean; error: string | null; busy: boolean; startedAt?: number; onStop(): void }) {
  const scroller = useRef<HTMLDivElement>(null)
  const inner = useRef<HTMLDivElement>(null)
  const stick = useRef(true)
  const v = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => (rows[i]?.type === 'tool' ? 28 : rows[i]?.type === 'user' ? 52 : 80),
    getItemKey: (i) => rows[i]!.key,
    overscan: 10,
    paddingStart: 24,
    paddingEnd: 24,
  })

  // Stay pinned to the newest line while the person is at the bottom; let them read back otherwise.
  useLayoutEffect(() => {
    const el = scroller.current
    if (el && stick.current) el.scrollTop = el.scrollHeight
  })
  useEffect(() => {
    const el = inner.current
    if (!el) return
    const ro = new ResizeObserver(() => {
        if (stick.current && scroller.current) scroller.current.scrollTop = scroller.current.scrollHeight
    })
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && busy && !(e.target instanceof HTMLTextAreaElement)) onStop()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [busy, onStop])

  return (
    <div
      ref={scroller}
      className="scroll-y scroll-gutter min-h-0 flex-1"
      onScroll={(e) => {
        const el = e.currentTarget
        stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40
      }}
    >
      <div ref={inner} className="relative mx-auto w-full max-w-[calc(var(--spacing-lane)+var(--spacing-lane-gutters))] px-6" style={{ height: v.getTotalSize() }}>
        {v.getVirtualItems().map((item) => {
          const row = rows[item.index]!
          const prev = rows[item.index - 1]
          return (
            <div key={item.key} data-index={item.index} ref={v.measureElement} className="absolute right-6 left-6" style={{ transform: `translateY(${item.start}px)` }}>
              <div style={{ paddingTop: item.index === 0 ? 0 : row.type === 'turn' ? 4 : row.type === 'tool' && prev?.type === 'tool' ? 2 : 14 }}>
                <RowView row={row} />
              </div>
            </div>
          )
        })}
      </div>
      <div className="mx-auto w-full max-w-[calc(var(--spacing-lane)+var(--spacing-lane-gutters))] px-6 pb-4">
        {loading && rows.length === 0 && <Skeleton />}
        {error && rows.length === 0 && <div className="text-sm text-muted">{error}</div>}
        {!loading && !error && rows.length === 0 && <div className="text-sm text-faint">Nothing in this session yet</div>}
        {busy && <NowLine rows={rows} since={startedAt} />}
      </div>
    </div>
  )
}

function RowView({ row }: { row: Row }) {
  switch (row.type) {
    case 'user':
      return (
        <div className="arrive flex flex-col items-end">
          {row.from && <div className="mb-1 text-xs text-faint">From another session</div>}
          <div className="selectable max-w-[80%] rounded-modal bg-bubble px-3.5 py-2 text-base leading-[22px] whitespace-pre-wrap text-foreground">{row.text}</div>
        </div>
      )
    case 'text':
      return <Markdown text={row.text} streaming={row.streaming} />
    case 'thinking':
      return <Thinking text={row.text} />
    case 'tool':
      return <Tool row={row} />
    case 'approval':
      return (
        <div className="flex h-7 items-center gap-2 text-base">
          <TerminalSquare size={14} className="text-faint" />
          <span className="text-muted">{row.tool === 'AskUserQuestion' ? 'Asked you a question' : 'Asked to run a command'}</span>
          <span className="text-foreground">{decisionWord(row.decision)}</span>
        </div>
      )
    case 'turn':
      return (
        <div className="flex h-7 items-center text-xs text-faint">
          {[row.status === 'interrupted' ? 'Stopped' : row.status === 'error' ? 'Failed' : row.durationMs ? `Worked for ${duration(row.durationMs)}` : null, row.error].filter(Boolean).join(' · ')}
        </div>
      )
    case 'notice':
      return <div className={`text-sm ${row.error ? 'text-destructive' : 'text-muted'}`}>{row.text}</div>
  }
}

const decisionWord = (d?: string) => (d === 'allow' ? 'Allowed once' : d === 'allowSession' ? 'Allowed for this session' : d === 'deny' ? 'Denied' : d === 'expired' ? 'Not answered' : 'Waiting for you')

function Thinking({ text }: { text: string }) {
  const [open, setOpen] = useState(false)
  return (
    <div>
      <button onClick={() => setOpen(!open)} className="hover-fill -mx-2 flex h-7 items-center gap-1.5 rounded-control px-2 text-base text-muted">
        <ChevronRight size={14} className="transition-transform duration-[var(--duration-collapse)]" style={{ transform: open ? 'rotate(90deg)' : undefined }} />
        Thought
      </button>
      {open && <div className="selectable mt-1 ml-[7px] border-l border-line pl-3.5 text-sm whitespace-pre-wrap text-muted">{text}</div>}
    </div>
  )
}

function Tool({ row }: { row: ToolRow }) {
  const [open, setOpen] = useState(false)
  const lines = row.output?.split('\n') ?? []
  return (
    <div>
      <button onClick={() => setOpen(!open)} className="hover-fill -mx-2 flex min-h-7 w-[calc(100%+16px)] items-center gap-2 rounded-control px-2 text-left text-base">
        {row.done ? <TerminalSquare size={14} className="shrink-0 text-faint" /> : <LoaderCircle size={14} className="spin shrink-0 text-faint" />}
        <span className={row.done ? 'shrink-0 text-muted' : 'shimmer shrink-0'}>{row.verb}</span>
        <span className={`truncate font-mono text-sm ${row.isError ? 'text-destructive' : 'text-foreground'}`}>{row.summary}</span>
      </button>
      {open && (
        <div className="arrive mt-1.5 flex flex-col gap-1.5 pl-[22px]" style={{ ['--rise' as string]: '4px' }}>
          {row.output === undefined ? (
            <div className="text-xs text-faint">No result yet.</div>
          ) : (
            <pre className="selectable max-h-80 overflow-auto rounded-control bg-raised px-3 py-2 font-mono text-xs leading-[18px] whitespace-pre-wrap text-muted">
              {lines.slice(0, 400).join('\n')}
              {lines.length > 400 ? `\n… ${lines.length - 400} more lines` : ''}
            </pre>
          )}
        </div>
      )}
    </div>
  )
}

function NowLine({ rows, since }: { rows: Row[]; since?: number }) {
  const [now, setNow] = useState(Date.now())
  const start = useRef(since ?? Date.now())
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [])
  return (
    <div className="arrive flex h-7 max-w-[560px] items-center gap-2 pt-3.5 text-base" style={{ ['--rise' as string]: '6px' }}>
      <LoaderCircle size={14} className="spin text-working" />
      <span className="shimmer">{nowLine(rows)}</span>
      <span className="text-faint">· {clock(now - start.current)}</span>
      <span className="ml-2 text-xs text-faint">Esc to stop</span>
    </div>
  )
}

function Skeleton() {
  return (
    <div className="flex flex-col gap-3.5 pt-6">
      {[70, 92, 55, 80].map((w, i) => (
        <div key={i} className="breathe h-2.5 rounded bg-hover" style={{ width: `${w}%` }} />
      ))}
    </div>
  )
}

function ApprovalCard({ tool, input, description, remote, onAnswer }: { tool: string; input: any; description?: string; remote: boolean; onAnswer(d: 'allow' | 'allowSession' | 'deny'): Promise<unknown> }) {
  const [sending, setSending] = useState(false)
  const [copied, setCopied] = useState(false)
  const request = typeof input === 'string' ? input : (input?.command ?? input?.file_path ?? JSON.stringify(input, null, 2))
  const answer = async (d: 'allow' | 'allowSession' | 'deny') => {
    setSending(true)
    try {
      await onAnswer(d)
    } finally {
      setSending(false)
    }
  }
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !sending) void answer('allow')
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })
  const verb = tool === 'Bash' ? 'run a command' : tool === 'Write' || tool === 'Edit' ? 'change a file' : `use ${tool}`
  return (
    <div className="arrive mb-2 rounded-composer bg-surface px-2.5 py-1.5 shadow-lift ring-1 ring-line" style={{ ['--rise' as string]: '6px' }}>
      <div className="flex min-h-8 items-center gap-2 px-1.5 text-base font-medium text-foreground">
        <span className="size-2 rounded-full bg-waiting" />
        Claude Code wants to {verb}
      </div>
      {description && <div className="px-1.5 pb-1 text-sm text-muted">{description}</div>}
      <div className="relative rounded-control bg-well px-3 py-2">
        <pre className="selectable max-h-40 overflow-auto pr-6 font-mono text-sm leading-5 whitespace-pre-wrap text-foreground">{request}</pre>
        <button
          title="Copy"
          onClick={() => {
            void navigator.clipboard.writeText(request)
            setCopied(true)
            setTimeout(() => setCopied(false), 2000)
          }}
          className="hover-fill absolute top-1.5 right-1.5 flex size-6 items-center justify-center rounded-[8px] text-icon"
        >
          {copied ? <Check size={14} /> : <Copy size={14} />}
        </button>
      </div>
      <div className="mt-2 flex items-center gap-2 border-t border-line pt-3 pb-1">
        <span className="flex-1 text-xs text-muted">{sending ? 'Sending…' : remote ? 'On a cloud machine' : 'On this computer'}</span>
        <button disabled={sending} onClick={() => void answer('deny')} className="h-8 rounded-control border border-control-ring px-3.5 text-sm font-medium text-foreground hover:opacity-88 active:opacity-72 disabled:opacity-50">
          Deny
        </button>
        <button disabled={sending} onClick={() => void answer('allowSession')} className="h-8 rounded-control border border-control-ring px-3.5 text-sm font-medium text-foreground hover:opacity-88 active:opacity-72 disabled:opacity-50">
          Allow for this session
        </button>
        <button disabled={sending} onClick={() => void answer('allow')} className="flex h-8 items-center gap-1.5 rounded-control bg-primary px-3.5 text-sm font-medium text-primary-foreground hover:opacity-88 active:opacity-72 disabled:opacity-50">
          Allow <span className="text-2xs opacity-70">{window.nexus.platform === 'darwin' ? '⌘↵' : 'Ctrl ↵'}</span>
        </button>
      </div>
    </div>
  )
}

