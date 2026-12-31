// Shared by Menu, ContextMenu and Select: min width 200, p 4, the ring and the pop shadow. A row's corner is the box's less its
// padding. One fill slides from row to row, under the pointer and the arrows alike, as in a picker: `<MenuFill />`, first in the box.

export const menuContent = 'animate-pop relative isolate z-50 flex max-h-[min(640px,var(--radix-dropdown-menu-content-available-height,var(--radix-context-menu-content-available-height,var(--radix-select-content-available-height,420px))))] min-w-50 phone:max-w-[calc(100vw-24px)] flex-col gap-px overflow-y-auto rounded-md bg-menu floats p-1 shadow-pop ring-1 ring-ring-menu outline-none'
export const menuItem =
  'relative flex min-h-7 phone:min-h-11 shrink-0 cursor-default items-center gap-2.5 rounded-control px-2 text-sm text-foreground outline-none select-none data-[disabled]:opacity-45'
export const menuLabel = 'px-2 pt-1.5 pb-1 text-xs text-faint'
export const menuSeparator = '-mx-1 my-1 h-px shrink-0 bg-border'
