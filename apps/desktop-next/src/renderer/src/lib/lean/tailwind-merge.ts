// Stands in for the package of this name in the page (vite.renderer.ts), which is 11 KB packed. Only Streamdown asks for
// it, to let a class that is given win over one of its own. Nothing here gives it such a class: ui/lean.test.ts.
export const extendTailwindMerge = () => (classes: string) => classes
