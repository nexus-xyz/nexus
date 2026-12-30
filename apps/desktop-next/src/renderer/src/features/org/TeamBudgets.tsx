import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { cn } from '@/lib/cn'
import { Loaded, Note, Row, Section } from '@/features/settings'
import { call } from '@/services/platform'
import { Badge, Button, Tooltip } from '@/ui'
import type { TeamBudget } from '@shared/rest/teams'
import { estimateOf } from './format'
import { byNeed, type Pace, paceWords, spentWords } from './pace'
import { SetBudget } from './SetBudget'

const BADGES = { at: 'Used up', over: 'Over pace', near: 'Almost used up', within: undefined }


/** Each team's budget: what it used, and where it ends at this pace. Owners and admins set and change them. */
export function TeamBudgets() {
  const teams = useQuery({ queryKey: ['teams', 'budgets'], queryFn: () => call('teams.budgets') })
  const [now] = useState(Date.now)
  const can = !!teams.data?.canManage
  const [editing, setEditing] = useState<string | null>(null)
  return (
    <Section title="Team budgets" anchor="team-budgets">
      <Loaded query={teams} what="the team budgets" rows={2}>
        {({ teams, unset, failed }) => (
          <>
            {teams.length === 0 && !unset.length && !failed.length && <p className="py-3 text-sm text-muted-foreground">There are no teams yet.</p>}
            {byNeed(teams, now).map(({ slug, name, budget, pace }) => (
              <div key={slug} className="flex flex-col gap-2 py-3">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm">
                  <span className="text-base leading-5 text-foreground">{name}</span>
                  {BADGES[pace.state] && <Badge tone={pace.state === 'at' ? 'danger' : 'warning'}>{BADGES[pace.state]}</Badge>}
                  <span className="ml-auto flex items-center gap-2">
                    <span className="text-sm text-muted-foreground tabular-nums">{spentWords(budget)}</span>
                    {can && editing !== slug && (
                      <Button size="sm" aria-label={`Change the budget of ${name}`} onClick={() => setEditing(slug)}>
                        Change
                      </Button>
                    )}
                  </span>
                </div>
                <Meter name={name} budget={budget} pace={pace} />
                <p className="text-hint text-muted-foreground">{paceWords(budget, pace)}</p>
                {editing === slug && <SetTeamBudget slug={slug} name={name} budget={budget} close={() => setEditing(null)} />}
              </div>
            ))}
            {unset.map(({ slug, name }) =>
              editing === slug ? (
                <div key={slug} className="flex flex-col gap-2 py-3">
                  <span className="text-base leading-5 text-foreground">{name}</span>
                  <SetTeamBudget slug={slug} name={name} close={() => setEditing(null)} />
                </div>
              ) : (
                <Row key={slug} label={name}>
                  <span className="text-sm text-muted-foreground">No budget</span>
                  {can && (
                    <Button size="sm" aria-label={`Set a budget for ${name}`} onClick={() => setEditing(slug)}>
                      Set
                    </Button>
                  )}
                </Row>
              ),
            )}
            {failed.length > 0 && <Note tone="warning">{failed.length === 1 ? `Couldn't load the budget of ${failed[0]}.` : `Couldn't load the budgets of ${failed.length} teams.`}</Note>}
          </>
        )}
      </Loaded>
    </Section>
  )
}

function SetTeamBudget({ slug, name, budget, close }: { slug: string; name: string; budget?: TeamBudget; close(): void }) {
  return <SetBudget name={name} budget={budget} who={`${name} and the teams under it reach it`} queryKey={['teams', 'budgets']} save={(amount, period) => call('teams.setBudget', { slug, usd: amount, period })} close={close} />
}

function Meter({ name, budget: b, pace }: { name: string; budget: TeamBudget; pace: Pace }) {
  return (
    <div role="meter" aria-label={`Budget of ${name}`} aria-valuemin={0} aria-valuemax={b.limitUsd} aria-valuenow={b.spentUsd} className="relative h-1.5 rounded-full bg-muted">
      <div className={cn('h-full rounded-full', pace.state === 'at' ? 'bg-destructive' : pace.state !== 'within' ? 'bg-waiting' : 'bg-primary')} style={{ width: `${pace.spent * 100}%` }} />
      {pace.state !== 'at' && (
        <Tooltip label={`Where ${name} ends at this pace: about ${estimateOf(pace.expected)}`} side="top">
          {/* Wider than the line it draws, so that a pointer finds it. */}
          <span className="absolute -top-1 flex h-3.5 w-3 justify-center py-0.5" style={{ left: `calc(${pace.end * 100}% - 7px)` }}>
            <span className="w-0.5 rounded-full bg-foreground" />
          </span>
        </Tooltip>
      )}
    </div>
  )
}
