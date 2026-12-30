import { FileUp, Plus } from 'lucide-react'
import { useRef } from 'react'
import { Button, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger } from '@/ui'
import { Art } from './Art'
import { importFiles } from './importing'
import { ICONS } from './Item'
import { make, MAKES } from './make'

/** What Nexus can make, each with its drawing. */
export const Tiles = () => (
  <section aria-label="Make something new" className="@container mb-8">
    <h2 className="mb-3 text-sm font-medium text-foreground">Make something new</h2>
    <div className="grid grid-cols-3 gap-3 @lg:grid-cols-6">
      {MAKES.map(({ made, label }) => (
        <button key={made} type="button" onClick={() => make(made)} className="group flex flex-col gap-2 rounded-md text-sm text-muted-foreground hover:text-foreground">
          {/* 4 by 3, from the row and in whole pixels: from its own width, one of the six could round to a pixel more. */}
          <span className="transition-state block h-[round((100cqw-24px)/4,1px)] w-full @lg:h-[round((100cqw-60px)/8,1px)] overflow-hidden rounded-md ring-1 ring-ring-panel group-hover:ring-ring-control-hover">
            <Art made={made} />
          </span>
          {label}
        </button>
      ))}
    </div>
  </section>
)

export function NewButton() {
  const pickRef = useRef<HTMLInputElement>(null)
  return (
    <>
      <input
        ref={pickRef}
        type="file"
        accept=".csv,.tsv,.xlsx"
        hidden
        aria-label="CSV or Excel file"
        onChange={(event) => {
          importFiles([...(event.target.files ?? [])])
          event.target.value = ''
        }}
      />
      <Menu>
        <MenuTrigger asChild>
          <Button size="sm" icon={Plus}>
            New
          </Button>
        </MenuTrigger>
        <MenuContent align="end">
          {MAKES.map(({ made, label }) => (
            <MenuItem key={made} icon={ICONS[made]} movesFocus onSelect={() => make(made)}>
              {label}
            </MenuItem>
          ))}
          <MenuSeparator />
          <MenuItem icon={FileUp} movesFocus onSelect={() => pickRef.current?.click()}>
            Import CSV or Excel…
          </MenuItem>
        </MenuContent>
      </Menu>
    </>
  )
}
