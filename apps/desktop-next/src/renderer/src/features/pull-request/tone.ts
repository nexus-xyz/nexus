/** The colour of a pull request's icon, by its state. */
export const TONE: Record<string, string> = { open: 'text-success', draft: 'text-muted-foreground', merged: 'text-info', closed: 'text-destructive' }

const STATES = { open: ['Open', 'success'], draft: ['Draft', 'neutral'], merged: ['Merged', 'info'], closed: ['Closed', 'danger'] } as const
export const badgeOf = (state: string) => Object.hasOwn(STATES, state) ? STATES[state as keyof typeof STATES] : undefined
