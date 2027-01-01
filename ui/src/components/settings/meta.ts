// SPDX-License-Identifier: AGPL-3.0-or-later
import { BarChart3, Cpu, Info, Keyboard, Palette, PictureInPicture2, SlidersHorizontal, Smartphone, Smile, type LucideIcon } from 'lucide-react'
import type { Repository } from '../../types'

export type SectionMeta = { id: string; label: string; icon?: LucideIcon; keywords: string }
export type SectionGroup = { label: string; items: SectionMeta[] }

/** O que cada seção contém, para a busca do menu. */
export const groups = (repositories: Repository[]): SectionGroup[] => [
  {
    label: 'Personal',
    items: [
      { id: 'general', label: 'General', icon: SlidersHorizontal, keywords: 'preview tabs file editor vscode cursor open send enter newline message notifications sound chime ping knock alert' },
      { id: 'appearance', label: 'Appearance', icon: Palette, keywords: 'theme dark light motion animation' },
      { id: 'character', label: 'Character', icon: Smile, keywords: 'mascot pixel art sprite avatar import export' },
      { id: 'mascot', label: 'Floating mascot', icon: PictureInPicture2, keywords: 'pet screen overlay bubble mini chat maestro conductor shortcut hotkey tray notifications position' },
      { id: 'remote', label: 'Phone access', icon: Smartphone, keywords: 'phone mobile android iphone remote qr pair tailscale wifi network lan device apk' },
      { id: 'shortcuts', label: 'Keyboard shortcuts', icon: Keyboard, keywords: 'keys hotkeys bindings' },
      { id: 'models', label: 'Default models', icon: Cpu, keywords: 'model sonnet opus haiku permission mode plan ask accept edits auto autonomous' },
      { id: 'usage', label: 'Usage', icon: BarChart3, keywords: 'cost spend money model workspace' },
    ],
  },
  {
    label: 'Repositories',
    items: [
      ...repositories.map((r) => ({
        id: `repo:${r.id}`,
        label: r.name,
        keywords: 'setup archive script copy files env base branch repository remove',
      })),
    ],
  },
  {
    label: 'More',
    items: [{ id: 'about', label: 'About', icon: Info, keywords: 'daemon version connection token' }],
  },
]
