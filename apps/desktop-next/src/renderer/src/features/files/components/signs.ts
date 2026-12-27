import { Braces, Database, File, FileArchive, FileCode2, FileCog, FileImage, FileLock2, FileMusic, FilePlay, FileTerminal, FileText, type LucideIcon, Palette } from 'lucide-react'

// The sign of a file in the tree, by the end of its name.

const BY_END: readonly (readonly [LucideIcon, string])[] = [
  [FileCode2, 'ts tsx mts cts js jsx mjs cjs rs go py pyi rb java kt kts swift c h cc cpp cxx hh hpp cs php html htm xml vue svelte lua dart scala ex exs zig'],
  [Braces, 'json jsonc json5'],
  [Palette, 'css scss sass less'],
  [FileText, 'md markdown mdx txt rst pdf doc docx'],
  [FileImage, 'png jpg jpeg gif webp avif bmp ico svg'],
  [FilePlay, 'mp4 webm mov mkv'],
  [FileMusic, 'mp3 wav ogg flac m4a'],
  [FileArchive, 'zip gz tgz tar bz2 xz 7z'],
  [FileTerminal, 'sh bash zsh fish ps1 bat cmd'],
  [FileCog, 'toml yaml yml ini cfg conf env editorconfig gitignore gitattributes npmrc'],
  [Database, 'sql sqlite db'],
  [FileLock2, 'lock pem key crt'],
]
const signs = new Map(BY_END.flatMap(([sign, ends]) => ends.split(' ').map((end) => [end, sign] as const)))

export function signOf(name: string): LucideIcon {
  if (/^(Makefile|Dockerfile|Justfile)$/i.test(name)) return FileCog
  if (/-lock\.(json|yaml)$/.test(name)) return FileLock2
  return signs.get(name.slice(name.lastIndexOf('.') + 1).toLowerCase()) ?? File
}
