import { useState } from 'react'
import { Block } from '@/features/settings'
import { type Preset, PRESETS, setGlass, useGlass } from '@/models/glass'
import { Button, Chevron, Collapse } from '@/ui'
import { Range } from './Range'
import { Tiles } from '@/ui/Tiles'
import { MiniWindow } from './Tiles'

const NAMES: Record<Preset, string> = { opaque: 'Opaque', frost: 'Frost', glass: 'Glass' }
/** 100 is 32 px. */
const px = (blur: number) => Math.round(blur * 0.32)
const WHY = {
  'nothing-blurs': "This desktop can't blur behind windows, so Nexus stays opaque here.",
  system: "Your system's Reduce Transparency setting keeps the window opaque.",
}
/** How much of the desktop shows through the window. */
export function Transparency() {
  const { seeThrough, blur, preset, why } = useGlass()
  const [open, setOpen] = useState(false)
  return (
    <Block label="Transparency" anchor="transparency" hint={why && WHY[why]}>
      <Tiles
        label="Transparency"
        value={preset}
        onPick={(name) => setGlass(PRESETS[name])}
        options={(Object.keys(NAMES) as Preset[]).map((value) => ({ value, label: NAMES[value], picture: <MiniWindow through={PRESETS[value].seeThrough / 100} /> }))}
      />
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="transition-state mt-1.5 -mb-1 -ml-1 flex h-7 items-center gap-1.5 rounded-sm px-1 text-sm text-muted-foreground hover:text-foreground">
        <Chevron open={open} />
        Fine-tune
        {!open && !preset && <span className="text-faint">· Custom</span>}
      </button>
      <Collapse open={open}>
        <div className="flex flex-col gap-1 pt-1 pl-5">
          <Range label="Amount" value={seeThrough} min={0} max={100} step={5} shown={`${seeThrough}%`} onChange={(next) => setGlass({ seeThrough: next })} />
          <Range label="Blur" value={blur} min={0} max={100} step={5} shown={seeThrough === 0 ? '—' : px(blur) ? `${px(blur)} px` : 'Off'} disabled={seeThrough === 0} onChange={(next) => setGlass({ blur: next })} />
          {preset !== 'frost' && (
            <Button size="sm" variant="ghost" className="self-end" onClick={() => setGlass(PRESETS.frost)}>
              Reset to Frost
            </Button>
          )}
        </div>
      </Collapse>
    </Block>
  )
}
