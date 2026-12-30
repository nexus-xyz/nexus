import { type RefObject, useEffect, useRef, useState } from 'react'
import { PageAnswers } from './answers'
import { PermissionQuestion } from './Question'
import { Permissions, useQuestion } from './permissions'

/** The page in a frame. It stays the same as long as the frame does. */
export interface FramedPage {
  id?: string
  version?: number
  /** It shows changes that are not saved. */
  preview?: boolean
}

/** Answers what the code of the page in `frame` asks. `hear` gets its messages, and says whether it was a call. */
export function usePageCalls(frame: RefObject<HTMLIFrameElement | null>, about: FramedPage) {
  const [{ id, version, preview }] = useState(about)
  const [permissions] = useState(() => new Permissions(id ?? ''))
  const question = useQuestion(permissions)
  const answersRef = useRef<PageAnswers>(undefined)
  useEffect(() => {
    if (!id) return
    // The frame has no origin to name. Only its own window gets the answer.
    const answers = new PageAnswers({ id, version, preview, may: permissions.may, say: (message) => frame.current?.contentWindow?.postMessage(message, '*') })
    answersRef.current = answers
    return () => (answers.end(), permissions.end())
  }, [frame, id, version, preview, permissions])
  return {
    hear: (said: unknown) => answersRef.current?.hear(said) === true,
    question: question && <PermissionQuestion key={question} what={question} onAnswer={(yes) => permissions.answer(yes)} />,
  }
}
