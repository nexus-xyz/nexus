import { find, indexText, type Section } from './find'

const sections: Section[] = []
self.onmessage = ({ data }: MessageEvent<Section[] | string>) => {
  if (typeof data === 'string') self.postMessage({ words: data, ...find(sections, data) })
  else for (const section of indexText(data)) sections.push(section)
}
