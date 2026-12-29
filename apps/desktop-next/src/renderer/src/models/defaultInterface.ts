// A window opened with the default interface wears no colour theme, layout or background, and deletes nothing. The
// way into it (`?interface=default`, a crash, a menu item) comes with nexus-xyz/nexus#3444, which sets this once
// before the first draw. Until then it is always false, and tests set it.

let on = false

/** Whether this window shows the default interface. */
export const isDefaultInterface = () => on

/** Before the first draw (and in tests). */
export const setDefaultInterface = (value: boolean) => void (on = value)
