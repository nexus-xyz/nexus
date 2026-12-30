import { sayError } from '@/models/workbench/server'
import { Button } from '@/ui'

// A cloud machine that could not give Git the person's GitHub sign-in: nexus-host's words and Git's say nothing to a person.
// Any other refusal of a push keeps its own words.

export function isPushDenied(error: unknown) {
  if (!error) return false
  const said = `${(error as Error).message}\n${sayError(error)}`
  return said.includes('Could not register the GitHub credential') && said.includes("could not read Username for 'https://github.com")
}

export function PushDenied({ error, busy, onRetry }: { error: unknown; busy?: boolean; onRetry?(): void }) {
  return (
    <div role="alert" className="flex min-w-0 flex-col items-start gap-1 text-xs">
      <p className="text-foreground">The push didn&apos;t go through. Your commit isn&apos;t on GitHub yet.</p>
      <details className="max-w-full text-muted-foreground">
        <summary className="cursor-pointer">Details</summary>
        <p className="selectable max-h-24 overflow-auto whitespace-pre-wrap [overflow-wrap:anywhere]">{sayError(error)}</p>
      </details>
      {onRetry && (
        <Button size="sm" loading={busy} onClick={onRetry}>
          Try again
        </Button>
      )}
    </div>
  )
}
