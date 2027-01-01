// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useRef, useState, type ReactNode } from 'react'
import { ArrowLeft, Plus, Search } from 'lucide-react'
import { useStore } from '../state/ctx'
import { groups } from './settings/meta'
import { About, Appearance, General, Models, Repository, Shortcuts, Usage } from './settings/pages'
import { Character } from './settings/character'
import { Mascot } from './settings/mascot'
import { PhoneAccess } from './settings/remote'
import { BrandMark } from './parts'
import { TitleBar } from './TitleBar'

const pages: Record<string, () => ReactNode> = {
  general: General,
  appearance: Appearance,
  character: Character,
  mascot: Mascot,
  remote: PhoneAccess,
  shortcuts: Shortcuts,
  models: Models,
  usage: Usage,
  about: About,
}

export function SettingsView({ section }: { section: string }) {
  const { state, actions } = useStore()
  const [query, setQuery] = useState('')
  const search = useRef<HTMLInputElement>(null)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault()
        search.current?.focus()
      } else if (e.key === 'Escape' && !state.dialog && document.activeElement !== search.current) actions.goBack()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [actions, state.dialog])

  const sections = groups(state.repositories)
  const meta = sections.flatMap((g) => g.items).find((s) => s.id === section)
  // Uma seção de repositório pode ser aberta pela URL antes de o snapshot chegar.
  const current = meta?.id ?? (section.startsWith('repo:') ? section : 'general')
  const q = query.trim().toLowerCase()
  const visible = sections
    .map((g) => ({ ...g, items: g.items.filter((i) => !q || `${i.label} ${i.keywords}`.toLowerCase().includes(q)) }))
    .filter((g) => g.items.length || (g.label === 'Repositories' && !q))

  const Page = pages[current]
  const go = (id: string) => actions.go({ name: 'settings', section: id })

  return (
    <div className="settings">
      <nav className="settings-nav" aria-label="Settings">
        <TitleBar className="plain window-only" />
        <div className="settings-top">
          <button className="btn btn--text back" onClick={actions.goBack}>
            <ArrowLeft size={16} className="icon" aria-hidden="true" />
            Back
          </button>
          <span className="settings-brand">
            <BrandMark size={18} />
            Aidle
          </span>
        </div>
        <label className="settings-search">
          <Search size={14} className="icon" aria-hidden="true" />
          <span className="sr-only">Search settings</span>
          <input
            ref={search}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search settings"
            spellCheck={false}
          />
          <kbd>⌘F</kbd>
        </label>
        <div className="settings-scroll">
          {visible.map((g) => (
            <section key={g.label}>
              <div className="group-label">
                <span>{g.label}</span>
              </div>
              {g.items.map((i) => (
                <button key={i.id} className="nav-item" aria-current={i.id === current ? 'page' : undefined} onClick={() => go(i.id)}>
                  {i.icon ? <i.icon size={16} className="icon" aria-hidden="true" /> : <span className="repo-dot" aria-hidden="true">{i.label[0].toUpperCase()}</span>}
                  {i.label}
                </button>
              ))}
              {g.label === 'Repositories' && (
                <button className="nav-item" onClick={() => actions.openDialog({ type: 'repository' })}>
                  <Plus size={16} className="icon" aria-hidden="true" />
                  Add repository
                </button>
              )}
            </section>
          ))}
          {!visible.length && <p className="empty-line">No settings match “{query}”.</p>}
        </div>
      </nav>

      <main className="settings-main">
        <TitleBar className="plain window-only" />
        <div className="settings-page">
          <h1 className="title">{meta?.label ?? (current.startsWith('repo:') ? 'Repository' : 'General')}</h1>
          {current.startsWith('repo:') ? <Repository id={current.slice(5)} /> : Page && <Page />}
        </div>
      </main>
    </div>
  )
}
