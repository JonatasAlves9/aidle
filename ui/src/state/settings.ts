// Configurações do protótipo. Ficam no localStorage; no produto vão para o SQLite do daemon
// (globais) e para o registro do repositório (as de `repos`).
import { repoScripts, repos } from '../mock/data'
import type { PermissionMode } from '../types'

export type RepoSettings = { base: string; setup: string; run: string; copy: string }
export type McpServer = { id: string; name: string; command: string; enabled: boolean; builtin?: boolean }

export type Settings = {
  sendKey: 'enter' | 'mod-enter'
  followUp: 'steer' | 'queue'
  notifications: boolean
  sound: 'none' | 'chime' | 'ping'
  manualOrder: boolean
  longText: boolean
  caffeinate: boolean
  reduceMotion: boolean
  defaultModel: string
  defaultMode: PermissionMode
  prModel: string
  reviewModel: string
  artifactsAutoOpen: boolean
  artifactsIgnore: boolean
  branchPrefix: string
  defaultBase: string
  deleteBranch: boolean
  draftPr: boolean
  maxParallel: string
  claudePath: string
  env: { key: string; value: string }[]
  mcp: McpServer[]
  repos: Record<string, RepoSettings>
  logLevel: 'warn' | 'info' | 'debug'
  github: { connected: boolean; login: string }
}

export const defaultSettings = (): Settings => ({
  sendKey: 'enter',
  followUp: 'steer',
  notifications: true,
  sound: 'chime',
  manualOrder: false,
  longText: true,
  caffeinate: false,
  reduceMotion: false,
  defaultModel: 'Sonnet 5.5',
  defaultMode: 'ask',
  prModel: 'Haiku 5.5',
  reviewModel: 'Opus 5.5',
  artifactsAutoOpen: true,
  artifactsIgnore: true,
  branchPrefix: 'feat/',
  defaultBase: 'main',
  deleteBranch: true,
  draftPr: false,
  maxParallel: 'unlimited',
  claudePath: '/usr/local/bin/claude',
  env: [],
  mcp: [
    {
      id: 'aidle',
      name: 'aidle',
      command: 'Built in: create workspaces and sessions from an agent (planned for M5)',
      enabled: false,
      builtin: true,
    },
  ],
  repos: Object.fromEntries(
    repos.map((r) => [
      r.id,
      { base: 'main', setup: repoScripts[r.id].setup, run: repoScripts[r.id].run, copy: '.env*' },
    ]),
  ),
  logLevel: 'info',
  github: { connected: true, login: 'JonatasAlves9' },
})

const KEY = 'aidle-settings'

export function loadSettings(): Settings {
  const base = defaultSettings()
  try {
    const raw = localStorage.getItem(KEY)
    if (!raw) return base
    const saved = JSON.parse(raw) as Partial<Settings>
    return { ...base, ...saved, repos: { ...base.repos, ...saved.repos } }
  } catch {
    return base
  }
}

export function saveSettings(s: Settings) {
  try {
    localStorage.setItem(KEY, JSON.stringify(s))
  } catch {
    /* sem storage: vale só nesta sessão */
  }
}

export function resetSettings() {
  try {
    localStorage.removeItem(KEY)
    localStorage.removeItem('aidle-theme')
  } catch {
    /* ignora */
  }
}
