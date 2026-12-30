import { useState } from 'react'
import { accountActions, accountLine, Actions, useAbilities } from '@/features/connector-actions'
import { DangerRow, Row, Section, Waiting } from '@/features/settings'
import { connectorName } from '@/lib/names'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Sheet } from '@/ui'
import { ServiceGlyph, ServiceMark } from '@/ui/ServiceMark'
import type { Account, PrivacyView } from '@shared/nexus-agent/settings'
import { byService, revokeBody, revokedText } from './words'

const whose = (account: Account) => (account.mine ? 'Yours' : 'Organization')
const keyOf = (account: Account) => `${account.connector}:${account.account}:${account.mine}`

interface Retry {
  retry(): void
  busy: boolean
}

const Again = ({ retry, busy }: Retry) => <Button size="sm" loading={busy} onClick={retry}>Try again</Button>

/** The foot says what the privacy policy says (nexus.inc, section 3), which leaves "never" open: "We do not use it to train models." */
export function Accounts({ view, retry, busy }: { view: PrivacyView } & Retry) {
  const [open, setOpen] = useState<string>()
  const shown = view.accounts.find((one) => keyOf(one) === open)
  return (
    <>
      <Section title="Connected accounts" foot="Nexus doesn't train models on your data." anchor="privacy">
        {view.accountsError ? (
          <Row label="Couldn't load your accounts">
            <Again retry={retry} busy={busy} />
          </Row>
        ) : (
          byService(view.accounts).map((one) => (
            <Row
              key={keyOf(one)}
              lead={<ServiceMark id={one.connector} name={connectorName(one.connector)} />}
              label={
                <>
                  {connectorName(one.connector)} <span className="ml-1 text-sm break-all text-muted-foreground">{one.account}</span>
                </>
              }
              hint={one.error ? <span className="text-warning">Couldn&apos;t check what Nexus can do</span> : accountLine(one)}
              open={() => setOpen(keyOf(one))}
            >
              <span className="text-xs text-muted-foreground">{whose(one)}</span>
            </Row>
          ))
        )}
        {!view.accountsError && view.accounts.length === 0 && <Row label="No accounts connected" />}
      </Section>
      {shown && <Details account={shown} retry={retry} busy={busy} close={() => setOpen(undefined)} />}
      <Section anchor="revoke">
        <DangerRow
          label="Revoke all access"
          hint="Ends your agent links and disconnects your accounts."
          action="Revoke all access"
          confirm={{ title: 'Revoke all access?', body: revokeBody(view), run: () => call('nexus.revoke', { accounts: true }).then((ended) => notify(revokedText(ended), { tone: ended.failed ? 'error' : 'success', stays: ended.failed > 0 })) }}
        />
      </Section>
    </>
  )
}

/** What Nexus can do with one account. The page behind it stays where it was. */
function Details({ account, close, retry, busy }: { account: Account; close(): void } & Retry) {
  // Only the names come from here. Without them each action still has the words of the service.
  const abilities = useAbilities(account.connector)
  return (
    <Sheet open onOpenChange={(open) => !open && close()} title={connectorName(account.connector)} mark={<ServiceGlyph id={account.connector} name={connectorName(account.connector)} />} description={`${account.account} · ${whose(account)}`} className="w-[min(460px,calc(100vw-32px))]">
      {account.error ? (
        <Section>
          <Row label={`Couldn't check what Nexus can do with ${connectorName(account.connector)}`}>
            <Again retry={retry} busy={busy} />
          </Row>
        </Section>
      ) : (
        <Section title="Actions">{abilities.isPending ? <Waiting what="the actions" /> : <Actions actions={accountActions(account, abilities.data ?? [])} />}</Section>
      )}
    </Sheet>
  )
}
