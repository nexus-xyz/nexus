import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { Check } from 'lucide-react'

// A small popover menu (ui/menu.rs): min width 240, p 4, r 10, ring and pop shadow, 160 ms ease-out in.

export type MenuItem =
  | { label: string; hint?: string; icon?: ReactNode; checked?: boolean; disabled?: boolean; onSelect: () => void }
  | { divider: true }
  | { section: string }

export function Menu({ anchor, items, onClose, align = 'start', width }: { anchor: HTMLElement; items: MenuItem[]; onClose: () => void; align?: 'start' | 'end'; width?: number }) {
  const ref = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState<{ top: number; left: number; up: boolean } | null>(null)
  const [active, setActive] = useState(-1)
  const actionable = items.map((it, i) => ('onSelect' in it && !it.disabled ? i : -1)).filter((i) => i >= 0)

  useLayoutEffect(() => {
    const r = anchor.getBoundingClientRect()
    const el = ref.current
    const h = el?.offsetHeight ?? 200
    const w = el?.offsetWidth ?? 240
    const up = r.bottom + 8 + h > window.innerHeight - 12
    const top = up ? r.top - 8 - h : r.bottom + 8
    let left = align === 'end' ? r.right - w : r.left
    left = Math.max(12, Math.min(left, window.innerWidth - w - 12))
    setPos({ top: Math.max(12, top), left, up })
  }, [anchor, align])

  useEffect(() => {
    const down = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node) && !anchor.contains(e.target as Node)) onClose()
    }
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        const at = actionable.indexOf(active)
        const next = e.key === 'ArrowDown' ? actionable[(at + 1) % actionable.length] : actionable[(at - 1 + actionable.length) % actionable.length]
        setActive(next ?? -1)
      } else if (e.key === 'Enter' && active >= 0) {
        e.preventDefault()
        const it = items[active]
        if (it && 'onSelect' in it) {
          it.onSelect()
          onClose()
        }
      }
    }
    window.addEventListener('pointerdown', down, true)
    window.addEventListener('keydown', key, true)
    return () => {
      window.removeEventListener('pointerdown', down, true)
      window.removeEventListener('keydown', key, true)
    }
  }, [anchor, onClose, active, items, actionable])

  return createPortal(
    <div
      ref={ref}
      role="menu"
      className="menu-in no-drag fixed z-50 flex max-h-[420px] flex-col gap-px overflow-y-auto rounded-[10px] border border-[var(--nx-menu-ring)] bg-menu p-1 shadow-pop backdrop-blur-xl"
      style={{ top: pos?.top ?? -9999, left: pos?.left ?? -9999, minWidth: width ?? 240, ['--rise' as string]: pos?.up ? '-4px' : '4px' }}
    >
      {items.map((it, i) =>
        'divider' in it ? (
          <div key={i} className="mx-1.5 my-1 h-px bg-line" />
        ) : 'section' in it ? (
          <div key={i} className="px-2.5 pt-1.5 pb-0.5 text-label font-medium text-faint">
            {it.section}
          </div>
        ) : (
          <button
            key={i}
            role="menuitem"
            disabled={it.disabled}
            onMouseEnter={() => setActive(i)}
            onClick={() => {
              it.onSelect()
              onClose()
            }}
            className={`flex items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-row text-foreground disabled:opacity-40 ${active === i ? 'bg-menu-hover' : ''}`}
          >
            {it.icon && <span className="flex size-4 items-center justify-center text-icon">{it.icon}</span>}
            <span className="min-w-0 flex-1 truncate">{it.label}</span>
            {it.hint && <span className="text-xs text-muted">{it.hint}</span>}
            {it.checked && <Check size={14} />}
          </button>
        ),
      )}
    </div>,
    document.body,
  )
}

/** A trigger that owns its menu's open state. */
export function useMenu() {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null)
  return {
    anchor,
    open: (e: { currentTarget: HTMLElement }) => setAnchor((a) => (a ? null : e.currentTarget)),
    close: () => setAnchor(null),
  }
}
