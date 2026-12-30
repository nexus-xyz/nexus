import { useState } from 'react'
import { Camera } from 'lucide-react'
import { PersonAvatar, PHOTO_DIALOG } from '@/features/faces'
import { NeedsAccount } from '@/features/needs-account'
import { Row, Section, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { useSignedIn } from '@/models/account'
import { orgName, pickOrg, useOrgs } from '@/models/orgs'
import { openOverlay } from '@/models/overlay'
import { site } from '@/services/site'
import { Button, Icon, Select, Tooltip } from '@/ui'
import { leave } from './leave'

/** Who is signed in, and the organization they work in. */
export function Account() {
  const account = useSignedIn()
  const access = useAccess()
  const web = useWeb()
  const orgs = useOrgs()
  const [asks, setAsks] = useState(false)
  if (!account) {
    return (
      <NeedsAccount what="account" className="mb-5" />
    )
  }
  const here = account.org ?? ''
  const options = (orgs.data ?? []).map((org) => ({ value: org.id, label: orgName(org) }))
  if (here && !options.some(({ value }) => value === here)) options.unshift({ value: here, label: account.orgName ?? here })
  return (
    <>
      <Section foot={site ? undefined : 'Signing out also signs out any other Nexus app on this computer.'}>
        <Row
          lead={
            <Tooltip label="Change photo">
              <button type="button" aria-label="Change photo" onClick={() => openOverlay(PHOTO_DIALOG)} className="focus-ring transition-state relative flex shrink-0 rounded-full hover:opacity-85">
                <PersonAvatar person={account.user} name={account.userName ?? account.email} size={40} />
                <span aria-hidden className="absolute -right-1 -bottom-1 flex size-[18px] items-center justify-center rounded-full bg-menu text-icon shadow-pop ring-1 ring-ring-menu">
                  <Icon icon={Camera} size={11} />
                </span>
              </button>
            </Tooltip>
          }
          label={<span className="font-medium">{account.userName ?? account.email}</span>}
          hint={account.userName && account.email}
        >
          <Button size="sm" loading={asks} onClick={() => (setAsks(true), void leave(true).finally(() => setAsks(false)))}>
            Sign out
          </Button>
        </Row>
        <Row anchor="organization" label="Organization" hint={orgs.error ? `Couldn't load your other organizations. ${orgs.error.message}` : access.roleName && (access.personal ? 'Just you' : `Your role: ${access.roleName}`)}>
          <Select label="Organization" value={here} options={options} onValueChange={(org) => org !== here && pickOrg(org)} />
        </Row>
        <Row anchor="gateway" label="Nexus server">
          <span className="selectable text-sm text-muted-foreground">{account.gateway.replace(/^https?:\/\//, '')}</span>
        </Row>
      </Section>
      <Section>
        <Row label={site ? 'Name, emails and sign-in methods' : 'Sign-in methods'} anchor="sign-in-methods" hint={site ? undefined : 'Google, Apple and email code. Opens in your browser.'} open={() => web.signInMethods()} away />
      </Section>
    </>
  )
}
