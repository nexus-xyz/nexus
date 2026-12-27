import { Loaded, Row, Section, Status } from '@/features/settings'
import { useSignedIn } from '@/models/account'
import { navigate } from '@/models/navigation'
import { useDesktopData } from './data'
import { SettingsFile } from './SettingsFile'

const host = (url: string) => url.replace(/^https?:\/\//, '')

export function Gateways() {
  const data = useDesktopData()
  const account = useSignedIn()
  return (
    <>
      <Loaded query={data} what="your Nexus servers">
        {({ gateways, settingsPath }) => (
          <>
            <Section anchor="gateways" foot="You sign in to each server separately.">
              {account && (
                <Row label={host(account.gateway)} hint={account.orgName ? `Signed in to ${account.orgName}` : 'Signed in'}>
                  <Status tone="good">Current</Status>
                </Row>
              )}
              {gateways
                .filter((g) => g.url.replace(/\/+$/, '') !== account?.gateway.replace(/\/+$/, ''))
                .map((g) => (
                  <Row key={g.url} label={host(g.url)} hint={g.org ? `Saved sign-in for ${g.org}` : 'No saved sign-in'} />
                ))}
              {!account && gateways.length === 0 && <Row label="api.nexus.inc" hint="Default" />}
            </Section>
            <SettingsFile path={settingsPath} />
          </>
        )}
      </Loaded>
      <Section anchor="routing">
        <Row label="Billing for each agent" open={() => navigate('settings', { section: 'agents' })} />
      </Section>
    </>
  )
}
