import { useState } from 'react'
import { Row, Section } from '@/features/settings'
import { setTabNotices, tabNotices } from '@/services/tabNotices'
import { Switch } from '@/ui'

/** Notifications of the browser, on the website. This browser keeps the choice, not the account. */
export function ThisBrowser() {
  const [state, setState] = useState(tabNotices)
  if (state === 'unsupported') return null
  return (
    <Section title="Sessions and Channels" anchor="computer">
      <Row label="Notifications in this browser" hint={state === 'blocked' ? "Your browser blocks notifications from Nexus. Allow them in your browser's settings for this site." : 'Shown when Nexus is open in a background tab.'}>
        <Switch label="Notifications in this browser" checked={state === 'on'} disabled={state === 'blocked'} onCheckedChange={(on) => void setTabNotices(on).then(setState)} />
      </Row>
    </Section>
  )
}
