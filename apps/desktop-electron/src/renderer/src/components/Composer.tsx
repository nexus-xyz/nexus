import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { ArrowUp } from 'lucide-react'

// The message box (ui/composer_parts.rs): r 16, 1 px ring that darkens on focus, composer shadow, 14.5 px input.
// Enter sends, Shift+Enter breaks the line, Esc stops a running turn.

export interface ComposerProps {
  placeholder: string
  busy?: boolean
  disabled?: boolean
  autoFocus?: boolean
  minRows?: number
  toolbar?: ReactNode
  onSend(text: string, now: boolean): Promise<void> | void
  onStop?(): void
  focusKey?: string
}

export function Composer({ placeholder, busy, disabled, autoFocus, minRows = 1, toolbar, onSend, onStop, focusKey }: ComposerProps) {
  const ref = useRef<HTMLTextAreaElement>(null)
  const [text, setText] = useState('')
  const [sending, setSending] = useState(false)
  const empty = !text.trim()

  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    el.style.height = '0px'
    const max = Math.max(38, Math.min(240, window.innerHeight * 0.25))
    el.style.height = `${Math.min(max, el.scrollHeight)}px`
  }, [text])

  useEffect(() => {
    if (autoFocus) ref.current?.focus()
  }, [autoFocus, focusKey])

  async function submit(now = false) {
    const body = text.trim()
    if (!body || sending || disabled) return
    setSending(true)
    try {
      await onSend(body, now)
      setText('')
    } catch (e) {
      console.warn(e)
      alert((e as Error).message)
    } finally {
      setSending(false)
      ref.current?.focus()
    }
  }

  return (
    <div
      className="group relative flex flex-col rounded-composer bg-surface shadow-composer ring-1 ring-composer-ring transition-shadow focus-within:ring-composer-ring-focus"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) {
          e.preventDefault()
          ref.current?.focus()
        }
      }}
    >
      <textarea
        ref={ref}
        rows={minRows}
        value={text}
        disabled={disabled}
        placeholder={placeholder}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault()
            void submit(e.metaKey || e.ctrlKey)
          } else if (e.key === 'Escape' && busy && onStop) {
            e.preventDefault()
            onStop()
          }
        }}
        className="selectable w-full resize-none bg-transparent px-4 pt-3 pb-1 text-input leading-[1.5] text-foreground outline-none placeholder:text-faint disabled:opacity-60"
        style={{ minHeight: minRows > 1 ? 48 : 38 }}
      />
      <div className="flex items-center gap-1 px-2 pb-2">
        <div className="flex min-w-0 flex-1 items-center gap-1">{toolbar}</div>
        {busy && empty && onStop ? (
          <button title="Stop (Esc)" onClick={onStop} className="relative ml-1 flex size-7 items-center justify-center rounded-full border border-control-ring">
            <svg className="spin absolute inset-[-1px]" style={{ animationDuration: 'var(--duration-stop-arc)' }} viewBox="0 0 30 30" width={30} height={30}>
              <circle cx="15" cy="15" r="14" fill="none" stroke="var(--nx-foreground)" strokeOpacity=".5" strokeWidth="1.5" strokeDasharray="18 70" strokeLinecap="round" />
            </svg>
            <span className="size-[9px] rounded-[2px] bg-foreground opacity-85" />
          </button>
        ) : (
          <button
            title={busy ? 'Queue' : 'Send'}
            disabled={empty || sending || disabled}
            onClick={() => void submit()}
            className="ml-1 flex size-7 items-center justify-center rounded-full bg-primary text-primary-foreground transition-opacity hover:opacity-88 active:opacity-72 disabled:opacity-40"
          >
            <ArrowUp size={16} strokeWidth={2.2} />
          </button>
        )}
      </div>
    </div>
  )
}
