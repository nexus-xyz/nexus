import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Icon, type IconType } from './Icon'

/** What a pane shows when it has nothing yet: an icon, one line, an optional hint and action. */
export function EmptyState({ icon, title, description, action, page, className }: { icon?: IconType; title: string; description?: string; action?: ReactNode; /** It is all there is of a view: its title is the view's heading. */ page?: boolean; className?: string }) {
  const Title = page ? 'h1' : 'div'
  return (
    <div className={cn('flex flex-col items-center justify-center gap-2 px-6 py-10 text-center', className)}>
      {icon && <Icon icon={icon} size={20} className="mb-1 text-faint" />}
      <Title className="text-base font-medium text-foreground">{title}</Title>
      {description && <div className="max-w-80 text-sm text-balance text-muted-foreground">{description}</div>}
      {action && <div className="mt-2">{action}</div>}
    </div>
  )
}
