import type { BoardSeed } from '../routes/board'
import type { World } from '../world'
import channels, { board } from './channels'

// Keep the incoming DM and its popup out of unrelated screenshots.
const messages: BoardSeed = {
  ...board,
  incoming: [
    { channel: 'dm/u_kit-u_sam', by: 'u_kit', text: 'Are you free at three?' },
    { channel: 'releases', by: 'u_kit', text: 'Draft notes are up.' },
  ],
}

export default { ...channels, rest: { board: messages } } satisfies World
