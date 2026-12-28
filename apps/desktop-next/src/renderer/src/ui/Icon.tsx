import type { LucideIcon, LucideProps } from 'lucide-react'
import { cn } from '@/lib/cn'

// Every icon in the app goes through here: Lucide's, with a line of one width at every size. `<Icon icon={Folder} />`.
// 18 px in a list of places, 16 px in a menu or a list, 15 px in a button (docs/VISUAL-SPEC.md, "Icons and keys").

export type IconType = LucideIcon

export interface IconProps extends Omit<LucideProps, 'ref' | 'strokeWidth'> {
  icon: LucideIcon
  size?: number
}

const LINE = 1.4

export function Icon({ icon: Glyph, size = 16, className, ...rest }: IconProps) {
  return <Glyph size={size} strokeWidth={(LINE * 24) / size} aria-hidden className={cn('shrink-0', className)} {...rest} />
}
