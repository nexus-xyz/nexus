import type { ReactNode } from 'react'
import type { Made } from './make'

// A small drawing of each kind of artifact: on the tile that makes one, and on a card with no picture. One colour each.

export const HUE: Record<Made, string> = {
  doc: 'var(--color-note-ice)',
  slides: 'var(--color-note-apricot)',
  site: 'var(--color-note-iris)',
  sheet: 'var(--color-note-mint)',
  design: 'var(--color-note-orchid)',
  board: 'var(--color-faint)',
}
export const wash = (hue: string, part: number, on = 'var(--color-card)') => `color-mix(in oklab, ${hue} ${part}%, ${on})`

const PAPER = 'var(--color-raised)'
const LINE = 'var(--color-selected)'
const EDGE = 'var(--color-ring-control)'
const Paper = ({ x, y, w, h = 120, r = 5 }: { x: number; y: number; w: number; h?: number; r?: number }) => <rect x={x} y={y} width={w} height={h} rx={r} fill={PAPER} stroke={EDGE} />
const Bar = ({ x, y, w, h = 4, fill = LINE }: { x: number; y: number; w: number; h?: number; fill?: string }) => <rect x={x} y={y} width={w} height={h} rx={Math.min(h / 2, 3)} fill={fill} />

const DRAWN: Record<Made, (hue: string) => ReactNode> = {
  doc: (hue) => (
    <>
      <Paper x={48} y={22} w={64} />
      <Bar x={57} y={33} w={30} h={5} fill={hue} />
      {[46, 41, 46, 28, 44, 38].map((w, at) => (
        <Bar key={at} x={57} y={46 + at * 9} w={w} h={3.5} />
      ))}
    </>
  ),
  slides: (hue) => (
    <>
      <rect x={50} y={20} width={72} height={46} rx={5} fill={wash(hue, 45, PAPER)} />
      <Paper x={34} y={32} w={82} h={52} />
      <Bar x={44} y={43} w={34} h={6} fill={hue} />
      <Bar x={44} y={56} w={24} h={3.5} />
      <Bar x={44} y={64} w={28} h={3.5} />
      <circle cx={97} cy={61} r={10} fill={wash(hue, 45, PAPER)} />
      <path d="M97 61V51a10 10 0 0 1 10 10Z" fill={hue} />
    </>
  ),
  site: (hue) => (
    <>
      <Paper x={30} y={24} w={100} />
      {[0, 1, 2].map((dot) => (
        <circle key={dot} cx={39 + dot * 6} cy={32} r={1.8} fill={LINE} />
      ))}
      <path d="M30 40h100" stroke={EDGE} />
      <rect x={39} y={48} width={82} height={24} rx={3} fill={wash(hue, 45, PAPER)} />
      <Bar x={46} y={56} w={30} h={5} fill={hue} />
      {[0, 1, 2].map((box) => (
        <rect key={box} x={39 + box * 28.5} y={79} width={25} height={30} rx={3} fill={LINE} />
      ))}
    </>
  ),
  sheet: (hue) => (
    <>
      <Paper x={34} y={26} w={92} />
      <path d="M34 39V31a5 5 0 0 1 5-5h82a5 5 0 0 1 5 5v8Z" fill={wash(hue, 55, PAPER)} />
      <path d="M34 39h92M34 52h92M34 65h92M34 78h92M34 91h92M64 26v80M95 26v80" stroke={EDGE} />
      {[[41, 45, 16], [71, 45, 12], [41, 58, 13], [102, 58, 15], [41, 71, 17], [71, 71, 14], [41, 84, 12], [102, 84, 11]].map(([x, y, w]) => (
        <Bar key={`${x} ${y}`} x={x!} y={y!} w={w!} h={3.5} />
      ))}
      <rect x={95} y={65} width={31} height={13} fill="none" stroke={hue} strokeWidth={2} />
    </>
  ),
  design: (hue) => (
    <>
      <Paper x={36} y={24} w={42} h={62} />
      <rect x={42} y={30} width={30} height={22} rx={3} fill={wash(hue, 50, PAPER)} />
      <Bar x={42} y={58} w={24} h={3.5} />
      <Bar x={42} y={66} w={18} h={3.5} />
      <Paper x={86} y={36} w={38} h={38} />
      <circle cx={105} cy={55} r={10} fill={hue} />
      <path d="M86 36h38v38H86Z" fill="none" stroke={hue} strokeWidth={1.5} />
      {[[86, 36], [124, 36], [86, 74], [124, 74]].map(([x, y]) => (
        <rect key={`${x} ${y}`} x={x! - 2.5} y={y! - 2.5} width={5} height={5} fill={PAPER} stroke={hue} strokeWidth={1.5} />
      ))}
    </>
  ),
  board: () => (
    <>
      <rect x={34} y={26} width={30} height={28} rx={3} fill={wash(HUE.slides, 75, PAPER)} />
      <rect x={96} y={22} width={30} height={28} rx={3} fill={wash(HUE.sheet, 75, PAPER)} />
      <rect x={66} y={58} width={30} height={28} rx={3} fill={wash(HUE.site, 75, PAPER)} />
      <path d="M68 40c9-1 15-3 24-4M50 58c2 8 6 12 12 14M100 72c6-3 9-9 10-18" fill="none" stroke={HUE.board} strokeWidth={2} strokeLinecap="round" />
    </>
  ),
}

/** It fills its box, and stands on the box's lower edge. */
export const Art = ({ made }: { made: Made }) => (
  <svg aria-hidden viewBox="0 0 160 100" preserveAspectRatio="xMidYMax slice" className="block size-full" style={{ backgroundColor: wash(HUE[made], 13) }}>
    {DRAWN[made](HUE[made])}
  </svg>
)
