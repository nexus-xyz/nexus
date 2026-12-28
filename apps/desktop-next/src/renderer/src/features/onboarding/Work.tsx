import { Check } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { Button, Icon, Spinner } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'
import { goTo } from './state'
import { later, on, settled, StepFrame } from './StepFrame'
import { useWork } from './useWork'

/** Where the person's work is. Nexus reads what they connect here, and finds the first tasks in it. */
export function Work() {
  const { rows, known, connect, stop, error } = useWork()
  const has = rows.some(({ standing }) => standing?.connected)
  const next = () => {
    if (has) settled('work')
    else later('work')
    on('work')
  }
  return (
    <StepFrame
      step="work"
      title="Connect your work"
      waits={rows.some(({ waits }) => waits)}
      // The way on needs nothing here, so there is no second one.
      done
      error={error}
      next={{ label: 'Continue', run: next }}
      body={
        <>
          {rows.length > 0 && (
            <ul aria-label="Where your work is" className="divide-y divide-border rounded-md bg-sunk px-4 shadow-sunk">
              {rows.map(({ source, standing, waits }) => (
                <li key={source.id} aria-label={source.name} className="flex min-h-14 items-center gap-3 py-2">
                  <span data-joins={standing?.connected ? source.id : undefined} className="flex shrink-0">
                    <ServiceMark id={source.id} name={source.name} />
                  </span>
                  <span className="flex min-w-0 flex-1 flex-col">
                    <span className="flex items-center gap-1.5 text-sm font-medium text-foreground">
                      {source.name}
                      {standing?.connected && <Icon icon={Check} size={14} className="animate-arrive text-success" />}
                    </span>
                    <span role={waits ? 'status' : undefined} className="flex items-center gap-1.5 text-xs text-muted-foreground">
                      {waits && <Spinner size={12} />}
                      <span className="min-w-0 text-pretty wrap-anywhere">{waits ? 'Approve it in your browser' : (standing?.line ?? source.about)}</span>
                    </span>
                  </span>
                  {waits ? (
                    <Button size="sm" variant="ghost" aria-label={`Cancel ${source.name}`} className="text-muted-foreground" onClick={() => stop(source)}>
                      Cancel
                    </Button>
                  ) : (
                    known &&
                    !!standing?.missing.length && (
                      <Button size="sm" aria-label={`Connect ${source.name}`} onClick={() => void connect(source, standing)}>
                        Connect
                      </Button>
                    )
                  )}
                </li>
              ))}
            </ul>
          )}
          <p className="text-sm text-muted-foreground">
            Using something else?{' '}
            <button
              type="button"
              className="transition-state rounded-xs text-foreground underline-offset-3 hover:underline"
              onClick={() => {
                if (!has) later('work')
                goTo('done')
                navigate('settings', { section: 'connections' })
              }}
            >
              See all connectors
            </button>
          </p>
        </>
      }
    >
      Nexus finds work it can do for you. It asks before it sends or changes anything.
    </StepFrame>
  )
}
