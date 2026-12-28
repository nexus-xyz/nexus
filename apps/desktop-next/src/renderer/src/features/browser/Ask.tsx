import { Globe, ShoppingCart } from 'lucide-react'
import type { useWeb } from '@/models/web'
import { Button, Icon } from '@/ui'
import { useAim } from '@/ui/aim'
import { say } from './web'

type Asked = NonNullable<NonNullable<ReturnType<typeof useWeb>>['agent']['ask']>
/** The card itself. */
export function Ask({ session, ask }: { session: string; ask: Asked }) {
  const buys = ask.kind === 'purchase'
  // Its words do not say that it buys, but there is a price or a payment field on the page.
  const maybe = buys && ask.button !== undefined
  const aim = useAim(ask.id)
  const answer = (words: Parameters<typeof say>[1]) => say(session, words, ask.id)
  return (
    <section aria-label={maybe ? 'A click needs your approval' : buys ? 'A purchase needs your approval' : 'The agent wants to use the browser'} className="animate-arrive flex flex-col gap-3 rounded-lg bg-card p-3 shadow-panel ring-1 ring-ring-panel">
      <div className="flex items-start gap-2.5 px-1 pt-0.5">
        <Icon icon={buys ? ShoppingCart : Globe} size={16} className="mt-0.5 text-waiting" />
        <div className="min-w-0">
          <h3 className="text-sm font-medium [overflow-wrap:anywhere]">{maybe ? (ask.button ? `Click “${ask.button}” on ${ask.site}?` : `Click a button with no label on ${ask.site}?`) : buys ? `Buy on ${ask.site}${ask.price ? ` for ${ask.price}` : ''}?` : `Let the agent use the browser on ${ask.site}?`}</h3>
          <p className="text-sm text-muted-foreground">
            {maybe
              ? `The page has a price or a payment field${ask.price ? ` (${ask.price})` : ''}, so this may buy something. Check the page first. This approves only this one click.`
              : buys ? `${ask.price ? '' : 'The page shows no price. '}Check the page first. This approves only this one click.` : `The agent sees this site with your sign-in, and can click and type. It never types passwords, card numbers or IDs. You allow ${ask.site} only: in ${ask.fresh ? 'a new tab' : 'this tab'} and the tabs it opens from there, or in every tab of this session. It asks again for any other site.`}
          </p>
        </div>
      </div>
      <div className="flex flex-wrap items-center justify-end gap-2">
        <Button size="sm" variant="ghost" onClick={() => answer('deny')}>
          Don&apos;t allow
        </Button>
        {buys ? (
          <Button size="sm" variant="primary" {...aim(() => void answer('buy'))}>
            {maybe ? 'Click' : 'Buy'}
          </Button>
        ) : (
          <>
            <Button size="sm" {...aim(() => void answer('allow-session'))}>
              Always in this session
            </Button>
            <Button size="sm" variant="primary" {...aim(() => void answer('allow-tab'))}>
              {ask.fresh ? 'Allow in a new tab' : 'Allow this tab'}
            </Button>
          </>
        )}
      </div>
    </section>
  )
}
