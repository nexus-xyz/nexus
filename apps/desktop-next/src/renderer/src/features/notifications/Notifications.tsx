import { useQuery } from '@tanstack/react-query'
import { Loaded, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call, platform } from '@/services/platform'
import { site } from '@/services/site'
import { Checkbox, Switch } from '@/ui'
import { PushHere } from './PushHere'
import { ThisBrowser } from './ThisBrowser'
import { Pause, YourWork } from './ThisComputer'

const GROUPS = [
  ['usage_and_billing', 'Usage and billing', 'Limits, payments and plan changes'],
  ['requests_and_approvals', 'Requests and approvals', 'Access, new members, skills to approve'],
  ['automations_and_integrations', 'Automations and integrations', 'A rejected key, a lost connector'],
  ['account_and_security', 'Account and security', 'New keys, members and sign-ins'],
] as const
const CHANNELS = [
  ['email', 'Email'],
  ['push', 'Push'],
] as const

export function Notifications() {
  return (
    <>
      <Pause />
      <YourWork />
      {!platform().has.desktop && <ThisBrowser />}
      <Organization />
    </>
  )
}

function Organization() {
  const { signedIn, personal, orgName } = useAccess()
  const settings = useQuery({ queryKey: ['notifications'], queryFn: () => call('notifications.settings'), enabled: signedIn })
  const month = useQuery({ queryKey: ['notifications', 'month'], queryFn: () => call('notifications.monthReport'), enabled: signedIn, retry: false })
  const save = useSave(['notifications'])
  if (!signedIn) return null
  return (
    <Section title={personal || !orgName ? 'From your account' : `From ${orgName}`} anchor="matrix" action={save.status} foot={site ? 'All of them also appear in your Inbox. Push goes to your phone, and to each browser where you turn it on.' : 'All of them also appear in your Inbox. Push goes to your phone, and to browsers where you turn it on at nexus.inc.'}>
      <Loaded query={settings} what="your settings">
        {(all) => {
          const columns = CHANNELS.filter(([channel]) => all.some((one) => one.channel === channel))
          return (
            <>
              <div className="flex h-9 items-center text-xs text-muted-foreground">
                <span className="flex-1" />
                {columns.map(([channel, label]) => (
                  <span key={channel} className="w-20 text-center">
                    {label}
                  </span>
                ))}
              </div>
              {GROUPS.map(([group, label, blurb]) => (
                <div key={group} className="divide-y divide-border">
                  <div role="group" aria-label={label} className="flex min-h-11 items-center py-3">
                    <div className="min-w-0 flex-1 pr-4">
                      <div className="text-base leading-5 text-foreground">{label}</div>
                      <div className="mt-0.5 text-hint text-muted-foreground">{blurb}</div>
                    </div>
                    {columns.map(([channel, name]) => {
                      const one = all.find((s) => s.group === group && s.channel === channel)
                      return (
                        <span key={channel} className="flex w-20 justify-center text-sm">
                          {!one || !one.available ? (
                            <span className="text-faint" title={`${name} isn't available for these notifications`}>
                              –
                            </span>
                          ) : one.locked ? (
                            <span className="text-muted-foreground" title="Nexus always sends required notices, such as security changes">
                              Always
                            </span>
                          ) : (
                            <Checkbox label={`${label}: ${name}`} checked={one.on} disabled={save.busy} onCheckedChange={(on) => void save.save(() => call('notifications.set', { group, channel, on }))} />
                          )}
                        </span>
                      )
                    })}
                  </div>
                  {group === 'usage_and_billing' && month.data?.applies && (
                    <Row nested label="Monthly usage report" hint="Sent by email after each month ends." anchor="month-report">
                      <Switch label="Monthly usage report" checked={month.data.on} disabled={save.busy} onCheckedChange={(on) => void save.save(() => call('notifications.setMonthReport', { on }))} />
                    </Row>
                  )}
                </div>
              ))}
              {site && <PushHere save={save.save} busy={save.busy} />}
            </>
          )
        }}
      </Loaded>
    </Section>
  )
}
