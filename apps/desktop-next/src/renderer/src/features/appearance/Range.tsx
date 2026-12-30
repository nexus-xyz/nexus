import type { CSSProperties } from 'react'

/** A slider with its name before it and its value after it. */
export function Range({ label, shown, onChange, ...range }: { label: string; value: number; shown: string; min: number; max: number; step: number; disabled?: boolean; onChange(value: number): void }) {
  return (
    <label className="flex h-8 items-center gap-3 text-sm text-muted-foreground">
      <span className="w-40 shrink-0">{label}</span>
      {/* The part before the knob is filled: a gradient, which has to know where the knob's middle is. */}
      <input
        type="range"
        {...range}
        aria-valuetext={shown}
        onChange={(e) => onChange(Number(e.target.value))}
        style={{ '--at': (range.value - range.min) / (range.max - range.min) } as CSSProperties}
        className="h-6 min-w-0 flex-1 appearance-none rounded-full bg-sunk bg-clip-content bg-origin-content py-2.5 bg-[linear-gradient(var(--color-primary),var(--color-primary))] bg-[length:calc(8px+(100%-16px)*var(--at))_100%] bg-no-repeat outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-card disabled:opacity-40 [&::-webkit-slider-thumb]:size-4 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:bg-primary [&::-webkit-slider-thumb]:shadow-solid"
      />
      <span className="w-12 shrink-0 text-right text-foreground tabular-nums">{shown}</span>
    </label>
  )
}
