import { useEffect, useRef } from 'react'
import { ArrowLeft, ArrowRight, PanelLeft, SquarePen } from 'lucide-react'
import { back, forward, getState, navigate, setState, useApp } from '@/store/app'
import { Sidebar } from '@/views/Sidebar'
import { Home } from '@/views/Home'
import { Session } from '@/views/Session'
import { SignIn } from '@/views/SignIn'

// The window: a wash, the floating sidebar card inset 8 from the edges, and the main pane on the veil
// (ui/frost.rs). The sidebar column animates its width over 280 ms.

const MIN = 220
const MAX = 360

export function App() {
  const auth = useApp((s) => s.auth)
  const localOnly = useApp((s) => s.localOnly)
  const route = useApp((s) => s.route)
  const sidebar = useApp((s) => s.sidebar)
  const width = useApp((s) => s.sidebarWidth)
  const theme = useApp((s) => s.theme)
  const zoom = useApp((s) => s.zoom)
  const mac = window.nexus.platform === 'darwin'

  useEffect(() => {
    if (theme === 'system') delete document.documentElement.dataset.theme
    else document.documentElement.dataset.theme = theme
    window.nexus.setTheme(theme)
  }, [theme])
  useEffect(() => {
    document.documentElement.style.zoom = String(zoom)
  }, [zoom])

  useEffect(
    () =>
      window.nexus.onMenu((ch) => {
        const s = getState()
        if (ch === 'new-session') navigate({ kind: 'home' })
        else if (ch === 'toggle-sidebar') setState({ sidebar: !s.sidebar })
        else if (ch === 'zoom-in') setState({ zoom: Math.min(2, +(s.zoom + 0.1).toFixed(2)) })
        else if (ch === 'zoom-out') setState({ zoom: Math.max(0.5, +(s.zoom - 0.1).toFixed(2)) })
        else if (ch === 'zoom-reset') setState({ zoom: 1 })
      }),
    [],
  )

  if (auth.status === 'checking') return <div className="drag h-full bg-ground" />
  if (auth.status === 'signed-out' && !localOnly) return <SignIn />

  const column = sidebar ? width + 16 : 0
  return (
    <div className="relative flex h-full bg-[var(--nx-wash,var(--nx-ground))]">
      <div className="relative shrink-0 overflow-hidden transition-[width] duration-[var(--duration-panel)] ease-[var(--ease-out)]" style={{ width: column }}>
        <aside
          className="absolute top-2 bottom-2 left-2 flex flex-col overflow-hidden rounded-panel bg-sidebar shadow-panel ring-1 ring-[var(--nx-panel-ring)] transition-opacity duration-[var(--duration-panel)]"
          style={{ width, opacity: sidebar ? 1 : 0 }}
        >
          <div className="drag flex h-11 shrink-0 items-center gap-1 pr-2" style={{ paddingLeft: mac ? 88 : 8 }}>
            <BarButton title="Hide sidebar" onClick={() => setState({ sidebar: false })}>
              <PanelLeft size={16} />
            </BarButton>
            <span className="flex-1" />
            <BarButton title="Back" onClick={back}>
              <ArrowLeft size={16} />
            </BarButton>
            <BarButton title="Forward" onClick={forward}>
              <ArrowRight size={16} />
            </BarButton>
          </div>
          <Sidebar />
        </aside>
        {sidebar && <ResizeHandle />}
      </div>
      <main className="relative flex min-w-0 flex-1 flex-col bg-ground">
        {!sidebar && (
          <div className="drag absolute top-0 left-0 z-10 flex h-11 items-center gap-1" style={{ paddingLeft: mac ? 96 : 16 }}>
            <BarButton title="Show sidebar" onClick={() => setState({ sidebar: true })}>
              <PanelLeft size={16} />
            </BarButton>
            <BarButton title="New session" onClick={() => navigate({ kind: 'home' })}>
              <SquarePen size={16} />
            </BarButton>
          </div>
        )}
        {route.kind === 'home' ? (
          <>
            <div className="drag h-11 shrink-0" />
            <div className="min-h-0 flex-1">
              <Home />
            </div>
          </>
        ) : (
          <div className="min-h-0 flex-1" style={{ paddingLeft: sidebar ? 0 : 96 }}>
            <Session key={`${route.source}|${route.id}`} source={route.source} id={route.id} />
          </div>
        )}
      </main>
    </div>
  )
}

function BarButton({ title, onClick, children }: { title: string; onClick(): void; children: React.ReactNode }) {
  return (
    <button title={title} onClick={onClick} className="hover-fill flex size-7 items-center justify-center rounded-control text-icon">
      {children}
    </button>
  )
}

/** A 6 px handle in the gap. Double-click resets; arrow keys resize. */
function ResizeHandle() {
  const start = useRef<{ x: number; w: number } | null>(null)
  return (
    <div
      role="separator"
      tabIndex={0}
      title="Drag to resize; double-click to reset"
      className="no-drag absolute top-0 right-[5px] bottom-0 w-1.5 cursor-col-resize"
      onDoubleClick={() => setState({ sidebarWidth: 256 })}
      onKeyDown={(e) => {
        const w = getState().sidebarWidth
        if (e.key === 'ArrowLeft') setState({ sidebarWidth: Math.max(MIN, w - 8) })
        if (e.key === 'ArrowRight') setState({ sidebarWidth: Math.min(MAX, w + 8) })
      }}
      onPointerDown={(e) => {
        start.current = { x: e.clientX, w: getState().sidebarWidth }
        e.currentTarget.setPointerCapture(e.pointerId)
      }}
      onPointerMove={(e) => {
        if (!start.current) return
        setState({ sidebarWidth: Math.max(MIN, Math.min(MAX, start.current.w + e.clientX - start.current.x)) })
      }}
      onPointerUp={() => (start.current = null)}
    />
  )
}
