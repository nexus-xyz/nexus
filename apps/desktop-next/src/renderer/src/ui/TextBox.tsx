import { forwardRef, type TextareaHTMLAttributes, useImperativeHandle, useLayoutEffect, useRef, useState } from 'react'

/**
 * A textarea that keeps the browser's own undo, by word and burst. React writes a controlled one's `defaultValue` on
 * every letter, and then undo goes back letter by letter. So the text is written only when it is not what is typed.
 */
export const TextBox = forwardRef<HTMLTextAreaElement, Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, 'value' | 'defaultValue'> & { value?: string }>(function TextBox({ value, ...rest }, ref) {
  const field = useRef<HTMLTextAreaElement>(null)
  useImperativeHandle(ref, () => field.current!, [])
  const [first] = useState(value)
  useLayoutEffect(() => {
    const box = field.current!
    if (value !== undefined && box.value !== value) box.value = value
  }, [value])
  return <textarea ref={field} defaultValue={first} {...rest} />
})
