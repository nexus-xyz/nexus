import { useQuery } from '@tanstack/react-query'
import { Copy } from 'lucide-react'
import { useState } from 'react'
import { Block, Loaded, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, Chevron, Collapse, Segmented } from '@/ui'
import type { DesignSystem, DesignVariable } from '@shared/rest/org'
import { canDraw, GROUPS, themeName, themesOf } from './designWords'

const SYNC = 'nexus design-system sync . --default'
const things = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`

export function Design() {
  const systems = useQuery({ queryKey: ['designSystems'], queryFn: () => call('org.designSystems') })
  return (
    <>
      <Loaded query={systems} what="the design systems">
        {(all) => (
          <Section anchor="design-systems">
            {all.map((one) => (
              <System key={one.id} system={one} />
            ))}
            {all.length === 0 && <Row label="No design systems" />}
          </Section>
        )}
      </Loaded>
      <Section title="Import from a repository" foot="Run it in the repository. It reads CSS variables, Tailwind config, tokens.json, DESIGN.md and the components folder.">
        <Row label={<code className="selectable font-hint text-sm">{SYNC}</code>}>
          <Button size="sm" icon={Copy} onClick={() => void navigator.clipboard.writeText(SYNC).then(() => notify('Copied'))}>
            Copy command
          </Button>
        </Row>
      </Section>
    </>
  )
}

function System({ system }: { system: DesignSystem }) {
  const save = useSave(['designSystems'])
  const admin = useAccess().can('org.settings')
  const [open, setOpen] = useState(false)
  return (
    <div>
      <Row label={system.name} hint={`${things(system.tokens, 'value')} · ${things(system.components, 'component')}`}>
        {save.status}
        <Badge>{system.builtIn ? 'Built in' : 'Synced'}</Badge>
        {system.isDefault ? (
          <Badge tone="success">Default</Badge>
        ) : (
          admin && (
            <Button size="sm" onClick={() => void save.save(() => call('org.makeDefaultDesignSystem', { id: system.id }), `New designs use ${system.name}.`)}>
              Make default
            </Button>
          )
        )}
        <Button size="sm" variant="ghost" aria-expanded={open} aria-label={`Colors and sizes of ${system.name}`} onClick={() => setOpen(!open)}>
          Colors and sizes
          <Chevron open={open} />
        </Button>
      </Row>
      <Collapse open={open}>
        <Detail id={system.id} name={system.name} />
      </Collapse>
    </div>
  )
}

function Detail({ id, name }: { id: string; name: string }) {
  const detail = useQuery({ queryKey: ['designSystems', id], queryFn: () => call('org.designSystem', { id }) })
  const [picked, setPicked] = useState(':root')
  return (
    <Loaded query={detail} what={`the colors and sizes of ${name}`}>
      {({ variables, notes, components }) => {
        const themes = themesOf(variables)
        const theme = themes.includes(picked) ? picked : (themes[0] ?? '')
        const shown = variables.filter((one) => one.selector === theme)
        return (
          <div className="border-t border-border pb-2">
            {themes.length > 1 && <Segmented className="mt-3.5" size="sm" label="Theme" value={theme} onValueChange={setPicked} options={themes.map((one) => ({ value: one, label: themeName(one) }))} />}
            {GROUPS.map(([label, kinds]) => {
              const of = shown.filter((one) => kinds.includes(one.kind))
              return (
                of.length > 0 && (
                  <Block key={label} label={label}>
                    <ul className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-x-4 gap-y-2">
                      {of.map((one) => (
                        <Value key={one.name} variable={one} />
                      ))}
                    </ul>
                  </Block>
                )
              )
            })}
            {shown.length === 0 && <p className="py-4 text-sm text-muted-foreground">No colors or sizes yet.</p>}
            {components.length > 0 && (
              <Block label="Components">
                <p className="selectable text-sm text-muted-foreground">{components.join(', ')}</p>
              </Block>
            )}
            {notes.trim() && (
              <Block label="Notes for the agent">
                <pre className="selectable max-h-64 overflow-y-auto rounded-md bg-sunk p-3 text-sm whitespace-pre-wrap text-muted-foreground">{notes.trim()}</pre>
              </Block>
            )}
          </div>
        )
      }}
    </Loaded>
  )
}

const Value = ({ variable: { name, value, kind } }: { variable: DesignVariable }) => (
  <li className="flex min-w-0 items-center gap-2.5">
    {kind === 'color' && canDraw(value) && <span aria-hidden className="size-7 shrink-0 rounded-sm ring-1 ring-border" style={{ backgroundColor: value }} />}
    <span className="min-w-0">
      <span className="selectable block truncate text-sm text-foreground" title={name}>
        {name.replace(/^--/, '')}
      </span>
      <span className="selectable block truncate text-xs text-faint" title={value}>
        {value}
      </span>
    </span>
  </li>
)
