import { scopedStore } from '@/models/scope'

/** The find field of the Work list. `asked` grows with each ask, so the field takes the focus again. */
export const useFind = scopedStore<{ open: boolean; asked: number }>(() => ({ open: false, asked: 0 }))
export const openFind = () => useFind.setState(({ asked }) => ({ open: true, asked: asked + 1 }))
