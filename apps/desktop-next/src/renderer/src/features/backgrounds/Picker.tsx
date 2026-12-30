import { Ban } from 'lucide-react'
import { type KeyboardEvent, useState } from 'react'
import { cn } from '@/lib/cn'
import { Icon, Segmented, Switch } from '@/ui'
import { artOf, choose, type Pick, useChoice } from './choice'
import { useReduced } from './motion'
import { sceneOf } from './pixel/scene'
import { chosenPalette } from '@/features/appearance'
import convergence from './tiles/convergence.webp'
import eclipse from './tiles/eclipse.webp'
import horizon from './tiles/horizon.webp'
import lattice from './tiles/lattice.webp'
import meadow from './tiles/meadow.webp'
import moire from './tiles/moire.webp'
import orbits from './tiles/orbits.webp'

const TILES = { eclipse, lattice, orbits, convergence, moire, horizon, meadow }
/** Coloured Meadow's tile: its sky, hills and grass, where the art has them. */
const MEADOW_TILE = 'linear-gradient(var(--color-meadow-sky) 45%, var(--color-meadow-hills) 55%, var(--color-meadow-grass) 62%)'
const NAMES: [Pick, string][] = [['none', 'None'], ['eclipse', 'Eclipse'], ['lattice', 'Lattice'], ['orbits', 'Orbits'], ['convergence', 'Convergence'], ['moire', 'Moiré'], ['horizon', 'Horizon'], ['meadow', 'Meadow'], ['daily', 'Daily']]

export function Picker() {
  const { pick, strength, motion, coloured, themeScene } = useChoice()
  const reduced = useReduced()
  const [now] = useState(() => Date.now())
  const hasScene = !!sceneOf(chosenPalette((s) => s.current))
  const off = pick === 'none' && !(hasScene && themeScene) && 'opacity-50'
  const press = (event: KeyboardEvent<HTMLDivElement>) => {
    const by = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: 4, ArrowUp: -4 }[event.key]
    if (!by) return
    event.preventDefault()
    const next = (NAMES.findIndex(([id]) => id === pick) + by + NAMES.length) % NAMES.length
    choose({ pick: NAMES[next]![0] })
    event.currentTarget.querySelectorAll('button')[next]?.focus()
  }
  return (
    <>
      <h2 className="px-1.5 pt-0.5 pb-1 text-xs text-faint">Background</h2>
      {hasScene && (
        <div className="mx-1.5 flex items-center gap-3 py-1.5">
          <span className="flex min-w-0 flex-1 flex-col">
            <span className="text-sm text-foreground">Theme background</span>
            <span className="text-xs text-faint">Your color theme's scene, in place of the one below</span>
          </span>
          <Switch label="Theme background" checked={themeScene} onCheckedChange={(themeScene) => choose({ themeScene })} />
        </div>
      )}
      <div role="radiogroup" aria-label="Background" className="grid grid-cols-4 gap-y-2.5 py-1.5" onKeyDown={press}>
        {NAMES.map(([id, name]) => {
          const art = artOf(id, now)
          return (
            <button key={id} type="button" role="radio" aria-checked={id === pick} tabIndex={id === pick ? 0 : -1} title={id === 'daily' ? 'A new one each day' : undefined} onClick={() => choose({ pick: id })} className="transition-state group/tile flex flex-col items-center gap-1 rounded-control text-xs text-muted-foreground hover:text-foreground aria-checked:text-foreground">
              <span className={cn('rounded-control p-px ring-[1.5px]', id === pick ? 'ring-foreground' : 'ring-transparent')}>
                <span className="flex h-[38px] w-15 items-center justify-center rounded-sm bg-background ring-1 ring-ring-control ring-inset">
                  {art ? <span className="size-full rounded-sm bg-foreground mask-cover mask-center" style={{ maskImage: `url(${TILES[art]})`, ...(art === 'meadow' && coloured && { background: MEADOW_TILE }) }} /> : <Icon icon={Ban} size={14} className="text-faint" />}
                </span>
              </span>
              {name}
            </button>
          )
        })}
      </div>
      <div className={cn('mx-1.5 mt-1', off)}>
        <Segmented size="sm" label="Strength" className="w-full *:flex-1" value={strength} onValueChange={(strength) => choose({ strength })} options={[{ value: 'faint', label: 'Faint' }, { value: 'normal', label: 'Normal' }, { value: 'bold', label: 'Bold' }]} />
      </div>
      <div className={cn('mx-1.5 mt-1 flex items-center gap-3 py-1.5', off)}>
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="text-sm text-foreground">Motion</span>
          <span className="text-xs text-faint">{reduced ? 'Off while Reduce motion is on' : 'The background moves slowly'}</span>
        </span>
        <Switch label="Motion" checked={motion && !reduced} disabled={reduced} onCheckedChange={(motion) => choose({ motion })} />
      </div>
      {artOf(pick, now) === 'meadow' && (
        <div className="mx-1.5 flex items-center gap-3 py-1.5">
          <span className="flex min-w-0 flex-1 flex-col">
            <span className="text-sm text-foreground">Coloured</span>
            <span className="text-xs text-faint">Sky, clouds and grass in colour</span>
          </span>
          <Switch label="Coloured" checked={coloured} onCheckedChange={(coloured) => choose({ coloured })} />
        </div>
      )}
    </>
  )
}
