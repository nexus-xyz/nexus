import { MutationObserver, notifyManager, onlineManager, QueryObserver } from '@tanstack/react-query'
import { expect, test, vi } from 'vitest'
import { askAgain, queryClient, readAgain } from './query'

test('back on screen, only what is read by the clock is read again', async () => {
  const polled = vi.fn(async () => 1)
  const once = vi.fn(async () => 1)
  const stops = [
    new QueryObserver(queryClient, { queryKey: ['polled'], queryFn: polled, refetchInterval: 60_000, staleTime: 0 }).subscribe(() => {}),
    new QueryObserver(queryClient, { queryKey: ['once'], queryFn: once, staleTime: 0 }).subscribe(() => {}),
  ]
  await vi.waitFor(() => expect([once.mock.calls.length, queryClient.isFetching()]).toEqual([1, 0]))
  askAgain()
  await vi.waitFor(() => expect(polled).toHaveBeenCalledTimes(2))
  expect(once).toHaveBeenCalledTimes(1)
  for (const stop of stops) stop()
})

test('without a network, this computer still answers, and what failed is read again when it is back', async () => {
  onlineManager.setOnline(false)
  const files = vi.fn(async () => ['a.ts'])
  const stop = new QueryObserver(queryClient, { queryKey: ['files'], queryFn: files, staleTime: 0 }).subscribe(() => {})
  await vi.waitFor(() => expect(queryClient.getQueryData(['files'])).toEqual(['a.ts']))
  expect(await new MutationObserver(queryClient, { mutationFn: async () => 'made' }).mutate()).toBe('made')
  queryClient.mount()
  onlineManager.setOnline(true)
  await vi.waitFor(() => expect(files).toHaveBeenCalledTimes(2))
  queryClient.unmount()
  stop()
})

test('a change during the first read is not lost', async () => {
  let folder = 'no files'
  let reads = 0
  const queryKey = ['changes of a session']
  const answers: (() => void)[] = []
  const queryFn = () => {
    const seen = folder
    reads++
    return new Promise<string>((done) => answers.push(() => done(seen)))
  }
  const end = new QueryObserver(queryClient, { queryKey, queryFn }).subscribe(() => {})
  folder = 'one file'
  const again = readAgain({ queryKey })
  answers.shift()!()
  await expect.poll(() => answers.length).toBe(1)
  answers.shift()!()
  await again
  expect([queryClient.getQueryData(queryKey), reads]).toEqual(['one file', 2])
  end()
})

test('who waits for a read goes on after the page has its answer', async () => {
  let name = 'bakery'
  const queryKey = ['name of a project']
  let shown: string | undefined
  // As useQuery listens.
  const stop = new QueryObserver(queryClient, { queryKey, queryFn: async () => name }).subscribe(notifyManager.batchCalls(({ data }) => void (shown = data)))
  await vi.waitFor(() => expect(shown).toBe('bakery'))
  name = 'Bakery shop'
  await queryClient.invalidateQueries({ queryKey })
  expect(shown).toBe('Bakery shop')
  stop()
})
