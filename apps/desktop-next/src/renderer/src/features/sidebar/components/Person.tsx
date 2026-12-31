import { useQueryClient } from '@tanstack/react-query'
import { KeyRound, Monitor, Moon, Palette, Plus, Sun } from 'lucide-react'
import { Suspense } from 'react'
import { PersonAvatar } from '@/features/faces'
import { EntryItems } from '@/features/menus'
import { NeedsAccount } from '@/features/needs-account'
import { useSignedIn, useStanding } from '@/models/account'
import { loadPart } from '@/models/registry'
import { Slot } from '@/models/registry/Slot'
import { OrgChecks, PublicPage, publicPage } from '@/features/org-menu'
import { ONE_ORG, useMarkedOrg, useOrgs, useStayPinned } from '@/models/orgs'
import { setTheme, useSettings } from '@/models/settings'
import { call } from '@/services/platform'
import { uiUrlFor, webSite } from '@shared/webUrl'
import { useAccountMenu } from '../accountMenu'
import { Menu, MenuContent, MenuItem, MenuPick, MenuSeparator, MenuTrigger, Popover, PopoverContent, PopoverTrigger, Spinner, Tooltip, useOwnPicture } from '@/ui'

const THEMES = [
  { value: 'system', label: 'Same as system', icon: Monitor },
  { value: 'light', label: 'Light', icon: Sun },
  { value: 'dark', label: 'Dark', icon: Moon },
] as const

/** The foot of the rail: who is signed in, or without an account one quiet way to be. */
export const Person = () => (useStanding() === 'none' ? <SignInHere /> : <Menued />)

function SignInHere() {
  const open = useAccountMenu((s) => s.open)
  const setOpen = (open: boolean) => useAccountMenu.setState({ open })
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button type="button" className="transition-state flex h-7 shrink-0 items-center rounded-control px-1 text-xs whitespace-nowrap text-muted-foreground hover:bg-hover hover:text-foreground data-[state=open]:bg-selected data-[state=open]:text-foreground">
          Sign in
        </button>
      </PopoverTrigger>
      <PopoverContent side="right" align="end" className="w-80 p-0">
        <NeedsAccount what="account" look="plain" onClose={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  )
}

/** Marked with the organization they act in. Its menu takes items from any feature too. */
function Menued() {
  const account = useSignedIn()
  const theme = useSettings((s) => s.theme)
  const client = useQueryClient()
  const { data: orgs = [], error, isPending, switching } = useOrgs()
  useStayPinned()
  const open = useAccountMenu((s) => s.open)
  const marked = useMarkedOrg(account?.org)
  const moving = marked !== account?.org
  const org = orgs.find(({ id }) => id === account?.org)
  const web = account && webSite(account.ui ?? uiUrlFor(account.gateway))
  const openWeb = (path: string) => void call('app.openExternal', { url: `${web}${path}` })
  const name = account?.userName ?? account?.email ?? (account ? 'You' : 'This computer')
  const logo = useOwnPicture(org?.logo)
  const label = org && !org.personal ? `${name}, ${org.name}` : name
  // Read on the way to the menu, so that it opens with its content.
  const ready = () => {
    void loadPart(OrgChecks)
    void loadPart(PublicPage)
    if (org && !org.personal) void client.prefetchQuery(publicPage)
  }
  return (
    <Menu open={open} onOpenChange={(open) => useAccountMenu.setState({ open })}>
      <Tooltip label={label} side="right" delay={300}>
        <MenuTrigger asChild>
          <button type="button" aria-label={label} onPointerEnter={ready} onFocus={ready} className="transition-state relative flex size-9 shrink-0 items-center justify-center rounded-control hover:bg-hover data-[state=open]:bg-selected">
            <PersonAvatar person={account?.user} name={name} size={26} className="bg-pressed!" />
            <Slot name="person.mark" />
            {moving ? (
              <span aria-hidden className="absolute -right-0.5 -bottom-0.5 flex size-[13px] items-center justify-center rounded-xs bg-sidebar ring-2 ring-sidebar">
                <Spinner size={11} />
              </span>
            ) : org && !org.personal && (
              <span aria-hidden data-initials={logo ? undefined : org.name.slice(0, 1).toUpperCase()} className="absolute -right-0.5 -bottom-0.5 flex size-[13px] items-center justify-center overflow-hidden rounded-xs bg-foreground text-[8px] leading-none font-semibold text-background ring-2 ring-sidebar before:content-[attr(data-initials)]">
                {logo && <img src={logo} alt="" className="absolute inset-0 size-full bg-paper object-cover" />}
              </span>
            )}
          </button>
        </MenuTrigger>
      </Tooltip>
      <MenuContent side="right" align="end" className="max-h-(--radix-dropdown-menu-content-available-height)! max-w-80">
        {account && (
          <>
            {account.email && <p className="truncate px-2 pt-1.5 pb-1 text-xs text-faint">{account.email}</p>}
            {isPending && <p className="flex h-8 items-center pr-2 pl-8.5 text-sm text-faint">Loading organizations…</p>}
            {error && <p className="max-w-64 px-2 py-1 text-xs text-destructive">Couldn't load your organizations: {error.message}</p>}
            <Suspense fallback={null}>
              <OrgChecks />
              <PublicPage />
            </Suspense>
            {switching ? (
              <MenuItem icon={Plus} onSelect={() => openWeb('/app/select-org')}>
                Add an organization
              </MenuItem>
            ) : (
              <p className="max-w-64 px-2 py-1 text-xs text-muted-foreground">{ONE_ORG}</p>
            )}
            <MenuSeparator />
            <MenuItem icon={KeyRound} onSelect={() => openWeb('/app/settings/account#account-methods')}>
              Sign-in methods
            </MenuItem>
          </>
        )}
        <MenuPick icon={Palette} label="Theme" value={theme} options={THEMES} onPick={setTheme} />
        <MenuSeparator />
        <Slot name="person.menu" />
        <EntryItems menu="person" about={{}} />
      </MenuContent>
    </Menu>
  )
}
