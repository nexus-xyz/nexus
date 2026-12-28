import { beforeEach, describe, expect, it, vi } from 'vitest'

const sent = vi.hoisted(() => ({ replace: vi.fn(async () => true), file: vi.fn(async (_server: string, _session: string, file: { name: string }) => `att:${file.name}`), notify: vi.fn() }))
vi.mock('@/features/composer', () => ({ sendFile: sent.file, addFiles: vi.fn() }))
vi.mock('@/models/sessions', () => ({ knownSession: () => ({ server: 'local' }), replaceMessage: sent.replace }))
vi.mock('@/models/notices', () => ({ notify: sent.notify }))
vi.mock('@/models/drafts', () => ({ addToDraft: vi.fn() }))

const { askAgain, LOST } = await import('./again')

beforeEach(() => vi.clearAllMocks())

describe('asking again', () => {
  it('sends the message with its files', async () => {
    await askAgain('s', { seq: 4, text: 'What is this?', images: [{ type: 'image/png', data: 'aGk=', name: 'shot.png' }] })
    expect(sent.replace).toHaveBeenCalledWith('s', 4, 'What is this?', [expect.objectContaining({ name: 'shot.png', uploaded: expect.objectContaining({ id: 'att:shot.png' }) })])
  })

  it('takes nothing away when a file cannot be sent again', async () => {
    await askAgain('s', { seq: 4, text: 'What is this?', images: [{ type: 'image/png' }] })
    expect(sent.notify).toHaveBeenCalledWith(LOST, { tone: 'error' })
    sent.file.mockRejectedValueOnce(new Error('offline'))
    await askAgain('s', { seq: 4, text: 'What is this?', images: [{ type: 'image/png', data: 'aGk=' }] })
    expect(sent.replace).not.toHaveBeenCalled()
  })
})
