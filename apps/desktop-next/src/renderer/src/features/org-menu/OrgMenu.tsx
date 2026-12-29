import { useQuery } from '@tanstack/react-query'
import { ArrowUpRight, UserRound } from 'lucide-react'
import { useSignedIn } from '@/models/account'
import { type OrgChoice, orgName, pickOrg, runningIn, useLiveRuns, useMarkedOrg, useOrgs } from '@/models/orgs'
import { call } from '@/services/platform'
import { Avatar, Icon, MenuCheckItem, MenuContent, MenuItem, Spinner } from '@/ui'
import { uiUrlFor, webSite } from '@shared/webUrl'

/** 20 px in the place of an icon, so that the names begin where the other rows' do. The name beside it is what a screen reader says.
 *  `moving`: the app is on its way there. */
export function OrgMark({ org, moving = false }: { org: OrgChoice; moving?: boolean }) {
  if (moving)
    return (
      <span aria-hidden className="-m-0.5 flex size-5 shrink-0 items-center justify-center">
        <Spinner size={14} />
      </span>
    )
  if (org.personal)
    return (
      <span aria-hidden className="-m-0.5 flex size-5 shrink-0 items-center justify-center rounded-sm bg-selected">
        <Icon icon={UserRound} size={14} />
      </span>
    )
  return (
    <span aria-hidden className="-m-0.5 flex shrink-0">
      <Avatar name={org.name} src={org.logo} square size={20} className="bg-selected!" />
    </span>
  )
}

const roleOf = ({ personal, role }: OrgChoice) => (personal || !role ? undefined : role[0]!.toUpperCase() + role.slice(1))

/** A row for each organization that the person can go to. A pick moves the whole app. Beside another one where their
 *  agents work, how many: one pick goes there. Only inside an open menu, which reads that count while it shows. */
export function OrgChecks({ roles = false }: { roles?: boolean }) {
  const here = useSignedIn()?.org
  const marked = useMarkedOrg(here)
  const moving = marked !== here
  const runs = useLiveRuns()
  return useOrgs().data?.map((one) => (
    <MenuCheckItem key={one.id} checked={one.id === marked} disabled={moving} mark={<OrgMark org={one} moving={moving && one.id === marked} />} hint={[runningIn(one, runs, here), roles && roleOf(one)].filter(Boolean).join(' · ') || undefined} onSelect={() => one.id !== here && pickOrg(one.id)}>
      {orgName(one)}
    </MenuCheckItem>
  ))
}

/** Every organization that the person can go to, with their role there. */
export function OrgMenuContent() {
  return (
    <MenuContent align="end" className="max-h-(--radix-dropdown-menu-content-available-height)! max-w-80 min-w-64">
      <OrgChecks roles />
      <PublicPage />
    </MenuContent>
  )
}

/** Asked when the menu shows it, or the pointer is on the way there: the app's start asks nothing. */
export const publicPage = { queryKey: ['company-page'], queryFn: () => call('company.page'), retry: false }

/** The organization's page on the website, once it is there for everyone to see. */
export function PublicPage() {
  const account = useSignedIn()
  const mine = useOrgs().data?.find((org) => org.id === account?.org)
  const page = useQuery({ ...publicPage, enabled: !!mine && !mine.personal })
  const web = account && webSite(account.ui ?? uiUrlFor(account.gateway))
  if (!page.data?.shown || mine?.personal || !web || !account.orgSlug) return null
  return (
    <MenuItem icon={ArrowUpRight} onSelect={() => void call('app.openExternal', { url: `${web}/${encodeURIComponent(account.orgSlug!)}` })}>
      View public page
    </MenuItem>
  )
}
