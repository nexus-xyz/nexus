import { TerminalSquare } from 'lucide-react'
import { useApp } from '@/store/app'
import { retryLocal } from '@/store/actions'

// Says why local sessions can't run, only when they can't (docs/engineering/rules.md: speak up on failure only).

export function LocalBanner() {
  const local = useApp((s) => s.local)
  const text =
    local.state === 'held-by-gpui'
      ? 'The Nexus app is running Code sessions. Quit it, or turn on "Keep agents running" there, to use them here.'
      : local.state === 'no-service' || local.state === 'refused'
        ? (local.error ?? 'Local sessions are not available.')
        : local.state === 'unsupported'
          ? local.error
          : local.state === 'offline'
            ? `Reconnecting to this computer… ${local.error ?? ''}`
            : null
  if (!text) return null
  const canRetry = local.state !== 'unsupported' && local.state !== 'offline'
  return (
    <div className="arrive mt-3 flex items-center gap-3 rounded-composer border border-line bg-surface px-4 py-3 text-sm text-secondary">
      <TerminalSquare size={16} className="shrink-0 text-icon" />
      <span className="flex-1">{text}</span>
      {canRetry && (
        <button onClick={() => void retryLocal()} className="hover-fill h-7 rounded-control px-3 text-sm font-medium text-foreground">
          Try again
        </button>
      )}
    </div>
  )
}
