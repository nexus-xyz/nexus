import { useQueries } from '@tanstack/react-query'
import { call } from '@/services/platform'
import type { SceneImages } from '../choice'
import { hashOf, type PixelSceneBackground } from './scene'

/**
 * The scene's two images from Gateway, kept by their hash for as long as the app runs: an asset never changes. `none`:
 * no scene. `failed`: one of them is not there for this account, or could not be fetched.
 */
export function useSceneImages(scene: PixelSceneBackground | null): { state: SceneImages; scene?: string; mask?: string } {
  const hashes = scene ? [hashOf(scene.scene), hashOf(scene.mask)] : []
  const [art, mask] = useQueries({
    queries: hashes.map((hash) => ({ queryKey: ['catalog-asset', hash], queryFn: () => call('catalog.asset', { hash }), staleTime: Infinity, gcTime: Infinity, retry: 1, refetchOnWindowFocus: false })),
  })
  if (!scene || !art || !mask) return { state: 'none' }
  if (art.isPending || mask.isPending) return { state: 'loading' }
  if (!art.data || !mask.data) return { state: 'failed' }
  return { state: 'ready', scene: art.data, mask: mask.data }
}
