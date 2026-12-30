import { cn } from '@/lib/cn'
import { type LimitLeft, limitWords } from '@/lib/limits'
import { Skeleton } from './Display'

/**
 * A slim bar of what is USED, 0 to 100: it fills. Quiet while there is room, amber when little is left, and full red
 * when it is used up. `label` and `text` are what a screen reader hears. Without a label it only repeats a number beside it.
 */
export const Meter = ({ used, low, label, text, big, className }: { used: number; low?: boolean; label?: string; text?: string; /** On a page that is about it. */ big?: boolean; className?: string }) => (
  <span
    {...(label ? { role: 'meter', 'aria-label': label, 'aria-valuemin': 0, 'aria-valuemax': 100, 'aria-valuenow': used, 'aria-valuetext': text } : { 'aria-hidden': true })}
    className={cn('block overflow-hidden rounded-full', big ? 'h-1.5' : 'h-[3px]', used >= 100 ? 'bg-destructive/25' : low ? 'bg-waiting/25' : 'bg-selected', className)}
  >
    {used > 0 && <span className={cn('block h-full rounded-full', used >= 100 ? 'bg-destructive' : low ? 'bg-waiting' : 'bg-muted-foreground')} style={{ width: `max(${big ? 6 : 3}px, ${Math.min(100, used)}%)` }} />}
  </span>
)

const toneOf = ({ left, low }: LimitLeft) => (!left ? 'text-destructive' : low ? 'text-waiting' : 'text-foreground')
/** "62% used", or "Used up". */
export const UsedText = ({ of }: { of: LimitLeft }) => <span className={toneOf(of)}>{of.left ? `${of.used}% used` : 'Used up'}</span>

// Name, bar, words. The outer columns have one width everywhere, so the bars of all accounts on a page stand in one column.
const LINE = 'grid grid-cols-[1fr_auto] items-center gap-x-3 gap-y-1.5 @min-[500px]/limits:h-5 @min-[500px]/limits:grid-cols-[6.5rem_minmax(0,1fr)_18.5rem]'
const BAR = 'order-last col-span-2 @min-[500px]/limits:order-none @min-[500px]/limits:col-span-1'
const WIDE = 'hidden @min-[500px]/limits:inline'
const NARROW = '@min-[500px]/limits:hidden'

/** The limits of one account under each other: name, bar, what is used and when it resets. In a narrow place the bar goes under its words. */
export const LimitBars = ({ of, old, className }: { of: readonly LimitLeft[]; /** Read too long ago to pass for now. */ old?: boolean; className?: string }) => (
  <div className={cn('@container/limits text-hint tabular-nums', className)}>
    <div className="flex flex-col gap-2.5 @min-[500px]/limits:gap-0.5">
      {of.map((one) => (
        <div key={one.name} className={LINE}>
          <span aria-hidden title={one.name} className="truncate text-muted-foreground">
            {one.name}
          </span>
          <Meter big label={one.name} text={limitWords(one)} used={one.used} low={one.low} className={cn(BAR, old && 'opacity-50')} />
          <span aria-hidden className="whitespace-nowrap">
            {one.left ? (
              <>
                <span className="inline-block @min-[500px]/limits:w-19">
                  <UsedText of={one} />
                </span>
                {one.resets && (
                  <span className="text-muted-foreground">
                    <span className={WIDE}>Resets {one.resets}</span>
                    <span className={NARROW}> · resets {one.back}</span>
                  </span>
                )}
              </>
            ) : (
              <span className="text-destructive">
                Used up
                {one.resets && (
                  <>
                    <span className={WIDE}> until {one.resets}</span>
                    <span className={NARROW}> until {one.back}</span>
                  </>
                )}
              </span>
            )}
          </span>
        </div>
      ))}
    </div>
  </div>
)

/** Stands for limits that are still read, as tall as they will be. */
export const LimitsWaiting = ({ className }: { className?: string }) => (
  <div aria-hidden className={cn('@container/limits', className)}>
    <div className="flex flex-col gap-2.5 @min-[500px]/limits:gap-0.5">
      {[0, 1].map((one) => (
        <div key={one} className={cn(LINE, 'h-7')}>
          <Skeleton width={48} />
          <Skeleton className={cn(BAR, 'h-1.5! rounded-full!')} />
          <Skeleton width={56} />
        </div>
      ))}
    </div>
  </div>
)
