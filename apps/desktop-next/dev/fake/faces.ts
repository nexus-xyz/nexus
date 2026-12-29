import { readFileSync } from 'node:fs'
import { part } from './routes'
import type { World } from './world'

/** Drawn portraits. A photo's name is what Gateway would name the stored file: a new one, a new name. */
const drawn = (name: string) => readFileSync(new URL(`./faces/${name}.jpg`, import.meta.url))
const made = () => ({
  of: { u_sam: 'a'.repeat(32), u_ana: 'b'.repeat(32) } as Record<string, string | undefined>,
  files: { ['a'.repeat(32)]: drawn('sam'), ['b'.repeat(32)]: drawn('ana') } as Record<string, Buffer>,
})
export const faces = (world: World) => part(world, 'faces', made)
