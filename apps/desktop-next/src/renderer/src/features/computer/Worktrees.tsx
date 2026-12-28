import { useMemo, useState } from 'react'
import { confirm, Row, Section } from '@/features/settings'
import { notify } from '@/models/notices'
import { useLists } from '@/models/sessions'
import { useTick } from '@/lib/useTick'
import { now as clock } from '@/services/core'
import { Button } from '@/ui'
import { removeWorktrees, type Worktree, worktreesOf } from './worktreeList'

const FIRST = 6
const count = (n: number) => (n === 1 ? '1 worktree' : `${n} worktrees`)

/** The worktrees that sessions left on this computer. Nothing goes that would lose work: the computer refuses it. */
export function Worktrees() {
  const sessions = useLists((s) => s.sessions)
  const projects = useLists((s) => s.projects)
  const local = useMemo(() => [...sessions.values()].filter(({ server }) => server === 'local').map(({ row }) => row), [sessions])
  useTick(60_000)
  const all = worktreesOf(local, clock())
  const [kept, setKept] = useState<Record<string, string>>({})
  const [whole, setWhole] = useState(false)
  if (all.length === 0) return null
  const unused = all.filter((one) => one.unused)

  const remove = (which: readonly Worktree[]) =>
    confirm({
      title: which.length === 1 ? `Remove the worktree of “${which[0]!.title}”?` : `Remove ${count(which.length)}?`,
      body: `You can still read ${which.length === 1 ? 'the session' : 'the sessions'}, but the agent can't continue ${which.length === 1 ? 'it' : 'them'}. Branches are kept. A worktree with work that would be lost stays.`,
      action: 'Remove',
      danger: true,
      run: async () => {
        const why = await removeWorktrees(which.map(({ session }) => session))
        const left = Object.keys(why).length
        if (which.length === 1 && left) throw new Error(why[which[0]!.session])
        setKept((was) => ({ ...was, ...why }))
        const gone = which.length - left
        if (gone) notify(`Removed ${count(gone)}`, { tone: 'success', ...(left && { description: `${count(left)} stayed. The list says why.` }) })
        else notify('No worktree was removed', { description: 'The list says why.' })
      },
    })

  return (
    <Section
      title="Your worktrees"
      anchor="your-worktrees"
      action={
        unused.length > 1 && (
          <Button size="sm" onClick={() => remove(unused)}>
            Remove unused ({unused.length})
          </Button>
        )
      }
    >
      {(whole ? all : all.slice(0, FIRST)).map((one) => (
        <Row
          key={one.session}
          label={one.title}
          hint={
            <>
              {[projects.find(({ id }) => id === one.project)?.name, one.unused ?? (one.live ? 'Agent working' : 'In use')].filter(Boolean).join(' · ')}
              <span className="block font-hint break-all">{one.branch}</span>
              {kept[one.session] && <span className="block text-warning">Not removed: {kept[one.session]}</span>}
            </>
          }
        >
          {/* One in use keeps its agent going. It can go once its session is archived or long unused. */}
          {one.unused && (
            <Button size="sm" aria-label={`Remove the worktree of ${one.title}`} onClick={() => remove([one])}>
              Remove
            </Button>
          )}
        </Row>
      ))}
      {!whole && all.length > FIRST && <Row label={`Show all ${all.length}`} open={() => setWhole(true)} />}
    </Section>
  )
}
