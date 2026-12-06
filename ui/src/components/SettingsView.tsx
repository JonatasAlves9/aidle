import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { ArrowLeft, Search } from 'lucide-react'
import { useStore } from '../state/ctx'
import { allSections, groups } from './settings/meta'
import {
  Account,
  Advanced,
  Agents,
  Appearance,
  Artifacts,
  Environment,
  General,
  Git,
  Mcp,
  Models,
  Repository,
  Shortcuts,
  Usage,
} from './settings/pages'
import { BrandMark } from './parts'

const pages: Record<string, () => ReactNode> = {
  general: General,
  account: Account,
  usage: Usage,
  appearance: Appearance,
  shortcuts: Shortcuts,
  models: Models,
  artifacts: Artifacts,
  git: Git,
  agents: Agents,
  environment: Environment,
  mcp: Mcp,
  advanced: Advanced,
}

export function SettingsView({ section }: { section: string }) {
  const { actions } = useStore()
  const [query, setQuery] = useState('')
  const search = useRef<HTMLInputElement>(null)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f') {
        e.preventDefault()
        search.current?.focus()
      } else if (e.key === 'Escape' && document.activeElement !== search.current) actions.goBack()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [actions])

  const meta = allSections.find((s) => s.id === section) ?? allSections[0]
  const q = query.trim().toLowerCase()
  const visible = useMemo(
    () =>
      groups
        .map((g) => ({
          ...g,
          items: g.items.filter((i) => !q || `${i.label} ${i.keywords}`.toLowerCase().includes(q)),
        }))
        .filter((g) => g.items.length),
    [q],
  )

  const Page = pages[meta.id]
  const go = (id: string) => actions.go({ name: 'settings', section: id })

  return (
    <div className="settings">
      <nav className="settings-nav" aria-label="Settings">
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
                <button key={i.id} className="nav-item" aria-current={i.id === meta.id ? 'page' : undefined} onClick={() => go(i.id)}>
                  {i.icon ? <i.icon size={16} className="icon" aria-hidden="true" /> : <span className="repo-dot" aria-hidden="true">{i.label[0].toUpperCase()}</span>}
                  {i.label}
                </button>
              ))}
            </section>
          ))}
          {!visible.length && <p className="empty-line">No settings match “{query}”.</p>}
        </div>
      </nav>

      <main className="settings-main">
        <div className="settings-page">
          <h1 className="title">{meta.label}</h1>
          {meta.id.startsWith('repo:') ? <Repository id={meta.id.slice(5)} /> : Page && <Page />}
        </div>
      </main>
    </div>
  )
}
