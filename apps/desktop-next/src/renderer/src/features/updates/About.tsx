import { Row, Section, useWeb, Waiting } from '@/features/settings'
import { useDesktop } from '@/models/desktop'
import { UpdateRows } from './UpdateRows'

/** Which Nexus this is, how it gets the next one, and what a customer signs. */
export function About() {
  const state = useDesktop((s) => s.state)
  const { openUrl } = useWeb()
  if (!state) return <Waiting />
  return (
    <>
      <UpdateRows state={state} />
      <Section title="Legal">
        <Row anchor="privacy-policy" label="Privacy policy" away open={() => openUrl('https://nexus.inc/legal/privacy')} />
        <Row anchor="terms" label="Customer terms" away open={() => openUrl('https://nexus.inc/legal/customer-terms')} />
      </Section>
    </>
  )
}
