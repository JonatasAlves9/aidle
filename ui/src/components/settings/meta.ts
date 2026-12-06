import {
  BarChart3,
  Bot,
  Cpu,
  GitBranch,
  Keyboard,
  KeyRound,
  Palette,
  Plug,
  Shapes,
  SlidersHorizontal,
  UserRound,
  Wrench,
  type LucideIcon,
} from 'lucide-react'
import { repos } from '../../mock/data'

export type SectionMeta = { id: string; label: string; icon?: LucideIcon; keywords: string }
export type SectionGroup = { label: string; items: SectionMeta[] }

/** O que cada seção contém, para a busca do menu. */
export const groups: SectionGroup[] = [
  {
    label: 'Personal',
    items: [
      { id: 'general', label: 'General', icon: SlidersHorizontal, keywords: 'send enter newline follow-up steer queue notifications sound chime caffeinate sleep long text paste' },
      { id: 'account', label: 'Account', icon: UserRound, keywords: 'github gh sign in login device code claude code daemon connection' },
      { id: 'usage', label: 'Usage', icon: BarChart3, keywords: 'cost spend money tokens model workspace' },
      { id: 'appearance', label: 'Appearance', icon: Palette, keywords: 'theme dark light motion animation' },
      { id: 'shortcuts', label: 'Keyboard shortcuts', icon: Keyboard, keywords: 'keys hotkeys bindings' },
      { id: 'models', label: 'Default models', icon: Cpu, keywords: 'model sonnet opus haiku permission mode plan ask accept edits review' },
      { id: 'artifacts', label: 'Artifacts', icon: Shapes, keywords: 'context folder html preview gitignore' },
      { id: 'git', label: 'Git', icon: GitBranch, keywords: 'branch prefix base draft pull request delete merge' },
    ],
  },
  {
    label: 'Agents & environment',
    items: [
      { id: 'agents', label: 'Agents', icon: Bot, keywords: 'claude code path executable parallel permissions' },
      { id: 'environment', label: 'Environment', icon: KeyRound, keywords: 'env variables api key secret' },
      { id: 'mcp', label: 'MCP', icon: Plug, keywords: 'model context protocol servers tools' },
    ],
  },
  {
    label: 'Repositories',
    items: repos.map((r) => ({ id: `repo:${r.id}`, label: r.name, keywords: 'setup run script copy files env base branch repository' })),
  },
  {
    label: 'More',
    items: [{ id: 'advanced', label: 'Advanced', icon: Wrench, keywords: 'daemon port address logs data folder reset version' }],
  },
]

export const allSections = groups.flatMap((g) => g.items)
