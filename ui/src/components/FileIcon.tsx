// SPDX-License-Identifier: AGPL-3.0-or-later
import { File, FileBraces, FileCode, FileCog, FileImage, FileLock, FileTerminal, FileText, type LucideIcon } from 'lucide-react'

type Hue = 'blue' | 'cyan' | 'green' | 'yellow' | 'orange' | 'red' | 'purple' | 'pink' | 'gray'

const KINDS: [LucideIcon, Hue, string][] = [
  [FileCode, 'blue', 'ts tsx mts cts c h cpp hpp cc dart'],
  [FileCode, 'yellow', 'js jsx mjs cjs py'],
  [FileCode, 'orange', 'rs html htm java swift svelte astro xml'],
  [FileCode, 'cyan', 'go css scss sass less'],
  [FileCode, 'green', 'vue sql'],
  [FileCode, 'purple', 'kt kts cs php ex exs'],
  [FileCode, 'red', 'rb'],
  [FileBraces, 'yellow', 'json jsonc'],
  [FileCog, 'purple', 'toml yml yaml ini conf config xcconfig gradle properties'],
  [FileText, 'blue', 'md mdx'],
  [FileText, 'gray', 'txt log csv'],
  [FileTerminal, 'green', 'sh bash zsh fish ps1 bat'],
  [FileImage, 'pink', 'png jpg jpeg gif webp svg ico icns'],
  [FileLock, 'gray', 'lock'],
  [FileCog, 'yellow', 'env'],
  [FileCog, 'orange', 'gitignore gitattributes dockerignore'],
]

const BY_EXTENSION = new Map(KINDS.flatMap(([icon, hue, list]) => list.split(' ').map((e) => [e, { icon, hue }] as const)))

/** O ícone de um arquivo, na cor do tipo dele. */
export function FileIcon({ path, size = 14 }: { path: string; size?: number }) {
  const name = path.slice(path.lastIndexOf('/') + 1).toLowerCase()
  const extension = name.startsWith('.env') ? 'env' : name.slice(name.lastIndexOf('.') + 1)
  const { icon: Icon, hue } = BY_EXTENSION.get(extension) ?? { icon: File, hue: 'gray' }
  return <Icon size={size} className="icon file-icon" data-hue={hue} aria-hidden="true" />
}
