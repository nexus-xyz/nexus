import { ChevronDown, UserRound } from 'lucide-react'
import { type ReactElement, Suspense, useState } from 'react'
import { OrgRows } from '@/features/org-menu'
import { useSignedIn } from '@/models/account'
import { useMovingTo, useOrgs } from '@/models/orgs'
import { Avatar, Icon, Menu, MenuContent, MenuTrigger, Segmented, type SegmentedOption, Spinner } from '@/ui'
import type { Scope } from './rows'

interface Props {
  scope: Scope
  onChange(to: Scope): void
  /** The organization that is open. */
  name: string
  personal: boolean
  /** It has settings that this person sees. */
  has: boolean
}

/**
 * Whose settings: the person's own, or their organization's. Who has more than one goes to another here, by the arrow
 * or a second press on the half that is chosen. Their personal account has no settings of its own beside "You", so there
 * the second half only opens the menu: it is the way back.
 */
export function ScopePill({ scope, onChange, name, personal, has }: Props) {
  const { data: orgs = [], switching } = useOrgs()
  const moving = !!useMovingTo((s) => s.org)
  const [open, setOpen] = useState(false)
  const several = switching && orgs.length > 1
  if (!has && !several) return null
  const label = <OrgName name={personal ? 'Personal' : name || 'Organization'} personal={personal} moving={moving} />
  const arrow = <Icon icon={ChevronDown} size={12} className="shrink-0" />
  const menu = (trigger: ReactElement) => (
    <Menu open={open} onOpenChange={(next) => setOpen(next && !moving)}>
      <MenuTrigger asChild>{trigger}</MenuTrigger>
      {/* Every organization that the person can go to, with their role there. */}
      <MenuContent align="end" className="max-h-(--radix-dropdown-menu-content-available-height)! max-w-80 min-w-64">
        <Suspense fallback={null}>
          <OrgRows roles />
        </Suspense>
      </MenuContent>
    </Menu>
  )
  const org: SegmentedOption<Scope> = !several
    ? { value: 'org', label }
    : has
      ? {
          value: 'org',
          label,
          onAgain: () => !moving && setOpen(true),
          end: menu(
            <button type="button" aria-label="Switch organization" aria-disabled={moving || undefined} className="transition-state -m-0.5 mr-0 flex size-6 items-center justify-center justify-self-end rounded-sm border-2 border-transparent bg-clip-padding text-faint hover:bg-hover hover:text-foreground data-[state=open]:bg-selected data-[state=open]:text-foreground">
              {arrow}
            </button>,
          ),
        }
      : {
          value: 'org',
          label,
          instead: (look) =>
            menu(
              <button type="button" aria-label={`Switch organization, now ${personal ? 'Personal' : name}`} aria-disabled={moving || undefined} className={`${look} data-[state=open]:text-foreground`}>
                {label}
                {arrow}
              </button>,
            ),
        }
  // With an arrow the organization's half is the wider one: its name needs the room, "You" does not.
  return (
    <div className="shrink-0 px-2 pb-2" aria-busy={moving || undefined}>
      <Segmented<Scope> label="Whose settings" size="sm" value={has ? scope : 'you'} onValueChange={onChange} options={[{ value: 'you', label: 'You' }, org]} className={`flex! [&>button]:min-w-0 [&>button]:flex-1 ${several ? '[&>:last-child]:flex-[1.6]!' : ''}`} />
    </div>
  )
}

/** The organization's own logo stands before its name, or its first letter. */
function OrgName({ name, personal, moving }: { name: string; personal: boolean; moving: boolean }) {
  const org = useSignedIn()?.org
  const logo = useOrgs().data?.find(({ id }) => id === org)?.logo
  return (
    <span className="flex min-w-0 items-center justify-center gap-1.5" title={name}>
      <span aria-hidden className="flex shrink-0">
        {moving ? <Spinner size={14} className="mx-px" /> : personal ? <Icon icon={UserRound} size={14} className="mx-px" /> : <Avatar name={name} src={logo} square size={16} className="bg-pressed! text-[10px]!" />}
      </span>
      <span className="truncate">{name}</span>
    </span>
  )
}
