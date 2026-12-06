// Painel direito do workspace, no estilo do Conductor: em cima Artifacts / All files / Changes /
// Review, embaixo o dock com Setup / Run / Terminal. Os dois são independentes e redimensionáveis.
import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'
import {
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Eye,
  FileText,
  Folder,
  FolderOpen,
  GitPullRequest,
  Play,
  Plus,
  RotateCcw,
  Search,
  Square,
  X,
} from 'lucide-react'
import { artifacts, diffs, fileStats, repoFiles, repoScripts, type Artifact } from '../mock/data'
import { useStore } from '../state/ctx'
import { plural } from '../state/format'
import { checksSummary, prChecks } from '../state/derive'
import type { Workspace } from '../types'
import { ChangesPanel, TerminalPanel } from './RightPanel'

type UpperTab = 'artifacts' | 'files' | 'changes'
type DockTab = 'setup' | 'run' | `term-${number}`

// ── Botão "Create PR" com menu ─────────────────────────────────────────────────────
function PrButton({ workspace, changes }: { workspace: Workspace; changes: number }) {
  const { state, actions } = useStore()
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false)
    }
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    window.addEventListener('mousedown', close)
    window.addEventListener('keydown', esc)
    return () => {
      window.removeEventListener('mousedown', close)
      window.removeEventListener('keydown', esc)
    }
  }, [open])

  if (workspace.pr) {
    const pr = workspace.pr
    const checks = prChecks(pr)
    const tone = pr.state === 'merged' || checks === 'passing' ? 'positive' : checks === 'failing' ? 'negative' : 'warning'
    return (
      <div className="pr-bar">
        <button className="btn btn--sm" onClick={() => actions.showPr(workspace.id)} title="Open the pull request">
          <GitPullRequest size={14} className="icon" aria-hidden="true" />#{pr.number}
        </button>
        <span className="pr-status" data-tone={tone}>
          {checksSummary(pr)}
        </span>
      </div>
    )
  }
  if (changes === 0) return null

  if (!state.settings.github.connected)
    return (
      <button className="btn" onClick={() => actions.go({ name: 'settings', section: 'account' })}>
        <GitPullRequest size={16} className="icon" aria-hidden="true" />
        Connect GitHub to create a PR
      </button>
    )

  return (
    <div className="split" ref={ref}>
      <button className="btn split-main" onClick={() => actions.createPr(workspace.id)}>
        <GitPullRequest size={16} className="icon" aria-hidden="true" />
        Create PR
      </button>
      <button
        className="btn split-caret"
        aria-label="More pull request options"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <ChevronDown size={16} className="icon" aria-hidden="true" />
      </button>
      {open && (
        <div className="menu" role="menu">
          <button
            role="menuitem"
            onClick={() => {
              actions.createPr(workspace.id)
              setOpen(false)
            }}
          >
            Create draft PR
          </button>
          <button
            role="menuitem"
            onClick={() => {
              void navigator.clipboard?.writeText(workspace.branch)
              setOpen(false)
            }}
          >
            Copy branch name
          </button>
        </div>
      )}
    </div>
  )
}

// ── Miniaturas de artifacts (desenhadas, uma por tipo) ────────────────────────────────
function Thumb({ kind, large }: { kind: Artifact['kind']; large?: boolean }) {
  const s = large ? 1.6 : 1
  return (
    <svg viewBox="0 0 160 100" width={160 * s} height={100 * s} role="img" aria-label={`${kind} preview`}>
      <rect x="20" y="8" width="120" height="84" rx="4" fill="var(--raised)" stroke="var(--border)" />
      {kind === 'md' && (
        <g fill="var(--control)">
          <rect x="32" y="20" width="52" height="6" rx="2" fill="var(--faint)" />
          <rect x="32" y="34" width="96" height="4" rx="2" />
          <rect x="32" y="44" width="88" height="4" rx="2" />
          <rect x="32" y="54" width="92" height="4" rx="2" />
          <rect x="32" y="68" width="60" height="4" rx="2" />
        </g>
      )}
      {kind === 'html' && (
        <g>
          <rect x="20" y="8" width="120" height="14" rx="4" fill="var(--control)" />
          <rect x="30" y="30" width="50" height="50" rx="3" fill="var(--control)" />
          <rect x="88" y="30" width="42" height="10" rx="2" fill="var(--faint)" />
          <rect x="88" y="46" width="42" height="6" rx="2" fill="var(--control)" />
          <rect x="88" y="58" width="34" height="6" rx="2" fill="var(--control)" />
        </g>
      )}
      {kind === 'png' && (
        <g fill="var(--control)">
          <rect x="34" y="52" width="14" height="30" />
          <rect x="54" y="38" width="14" height="44" />
          <rect x="74" y="60" width="14" height="22" />
          <rect x="94" y="24" width="14" height="58" fill="var(--faint)" />
          <rect x="114" y="46" width="14" height="36" />
        </g>
      )}
    </svg>
  )
}

function CodeChangesThumb() {
  const rows = [
    [42, 'a'],
    [66, 'b'],
    [52, 'c'],
    [30, 'd'],
  ] as const
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden="true">
      <rect x="20" y="8" width="120" height="84" rx="4" fill="var(--raised)" stroke="var(--border)" />
      {rows.map(([w, k], i) => (
        <g key={k}>
          <rect x="24" y={20 + i * 16} width="112" height="12" fill="var(--diff-add)" />
          <rect x="30" y={24 + i * 16} width="3" height="4" fill="var(--positive)" />
          <rect x="40" y={24 + i * 16} width={w} height="4" rx="2" fill="var(--positive)" />
        </g>
      ))}
    </svg>
  )
}

const kindLabel: Record<Artifact['kind'], string> = { md: 'MD', html: 'HTML', png: 'PNG' }

function PrThumb() {
  return (
    <svg viewBox="0 0 160 100" width="160" height="100" aria-hidden="true">
      <rect x="20" y="8" width="120" height="84" rx="4" fill="var(--raised)" stroke="var(--border)" />
      <circle cx="36" cy="26" r="4" fill="none" stroke="var(--faint)" strokeWidth="2" />
      <rect x="46" y="23" width="30" height="6" rx="2" fill="var(--faint)" />
      <rect x="32" y="42" width="96" height="4" rx="2" fill="var(--control)" />
      <rect x="32" y="52" width="80" height="4" rx="2" fill="var(--control)" />
      <rect x="32" y="62" width="88" height="4" rx="2" fill="var(--control)" />
    </svg>
  )
}

function ArtifactsView({
  workspace,
  onOpenChanges,
}: {
  workspace: Workspace
  onOpenChanges: () => void
}) {
  const { actions } = useStore()
  const files = diffs[workspace.id] ?? []
  const items = artifacts[workspace.id] ?? []
  const [preview, setPreview] = useState<Artifact | null>(null)
  const add = files.reduce((s, f) => s + fileStats(f).add, 0)

  useEffect(() => {
    if (!preview) return
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && setPreview(null)
    window.addEventListener('keydown', esc)
    return () => window.removeEventListener('keydown', esc)
  }, [preview])

  const pr = workspace.pr
  if (!files.length && !items.length && !pr) {
    return (
      <div className="empty-block">
        No artifacts yet. Files Claude saves to <span className="mono">.context/</span> in this workspace (reports,
        screenshots, pages) show up here.
      </div>
    )
  }

  return (
    <>
      <ul className="artifacts">
        {files.length > 0 && (
          <li>
            <button className="artifact" onClick={onOpenChanges}>
              <span className="artifact-thumb">
                <CodeChangesThumb />
              </span>
              <span className="artifact-meta">
                <span className="mono" style={{ color: 'var(--positive)' }}>
                  +{add}
                </span>
                <span className="mono faint">{plural(files.length, 'file')}</span>
              </span>
              <span className="artifact-name">Code changes</span>
            </button>
          </li>
        )}
        {pr && (
          <li>
            <button className="artifact" onClick={() => actions.showPr(workspace.id)}>
              <span className="artifact-thumb">
                <PrThumb />
              </span>
              <span className="artifact-meta">
                <span className="mono">#{pr.number}</span>
                <span className="mono faint">{pr.state === 'merged' ? 'Merged' : 'Open'}</span>
              </span>
              <span className="artifact-name" title={pr.title}>
                {pr.title}
              </span>
            </button>
          </li>
        )}
        {items.map((a) => (
          <li key={a.id}>
            <button className="artifact" onClick={() => setPreview(a)}>
              <span className="artifact-thumb">
                <Thumb kind={a.kind} />
              </span>
              <span className="artifact-meta">
                <span className="mono faint">{kindLabel[a.kind]}</span>
              </span>
              <span className="artifact-name" title={a.name}>
                {a.name}
              </span>
            </button>
          </li>
        ))}
      </ul>

      {preview && (
        <div className="scrim" onMouseDown={(e) => e.target === e.currentTarget && setPreview(null)}>
          <div className="dialog dialog--wide" role="dialog" aria-modal="true" aria-label={preview.name}>
            <div className="dialog-head">
              <h2>{preview.name}</h2>
              <button className="icon-btn" aria-label="Close preview" onClick={() => setPreview(null)}>
                <X size={16} className="icon" aria-hidden="true" />
              </button>
            </div>
            {preview.kind === 'md' ? (
              <pre className="md-preview">{preview.body}</pre>
            ) : (
              <div className="img-preview">
                <Thumb kind={preview.kind} large />
                <p className="muted">Preview of a {kindLabel[preview.kind]} artifact (prototype).</p>
              </div>
            )}
          </div>
        </div>
      )}
    </>
  )
}

// ── Árvore de arquivos ─────────────────────────────────────────────────────────────
type TreeNode = { name: string; path: string; children: TreeNode[]; file: boolean }

function buildTree(paths: string[]): TreeNode[] {
  const root: TreeNode = { name: '', path: '', children: [], file: false }
  for (const p of paths) {
    let node = root
    const parts = p.split('/')
    parts.forEach((part, i) => {
      const path = parts.slice(0, i + 1).join('/')
      let child = node.children.find((c) => c.name === part)
      if (!child) {
        child = { name: part, path, children: [], file: i === parts.length - 1 }
        node.children.push(child)
      }
      node = child
    })
  }
  const sort = (n: TreeNode) => {
    n.children.sort((a, b) => Number(a.file) - Number(b.file) || a.name.localeCompare(b.name))
    n.children.forEach(sort)
  }
  sort(root)
  return root.children
}

function FilesView({ workspace, query, onOpenChanges }: { workspace: Workspace; query: string; onOpenChanges: () => void }) {
  const changed = useMemo(() => new Map((diffs[workspace.id] ?? []).map((f) => [f.path, f.status])), [workspace.id])
  const paths = useMemo(() => {
    const all = new Set([...(repoFiles[workspace.repoId] ?? []), ...changed.keys()])
    const q = query.trim().toLowerCase()
    return [...all].filter((p) => !q || p.toLowerCase().includes(q)).sort()
  }, [workspace.repoId, changed, query])
  const [closed, setClosed] = useState<Set<string>>(new Set())

  const toggle = (path: string) =>
    setClosed((c) => {
      const n = new Set(c)
      if (n.has(path)) n.delete(path)
      else n.add(path)
      return n
    })

  const render = (nodes: TreeNode[], depth: number) =>
    nodes.map((n) => {
      const pad = { paddingLeft: 20 + depth * 16 }
      if (!n.file) {
        const isClosed = closed.has(n.path) && !query
        return (
          <li key={n.path}>
            <button className="tree-row" style={pad} aria-expanded={!isClosed} onClick={() => toggle(n.path)}>
              {isClosed ? (
                <ChevronRight size={14} className="icon" aria-hidden="true" />
              ) : (
                <ChevronDown size={14} className="icon" aria-hidden="true" />
              )}
              {isClosed ? (
                <Folder size={14} className="icon" aria-hidden="true" />
              ) : (
                <FolderOpen size={14} className="icon" aria-hidden="true" />
              )}
              <span>{n.name}</span>
            </button>
            {!isClosed && <ul>{render(n.children, depth + 1)}</ul>}
          </li>
        )
      }
      const status = changed.get(n.path)
      return (
        <li key={n.path}>
          <button
            className="tree-row"
            style={{ ...pad, paddingLeft: pad.paddingLeft + 18 }}
            onClick={status ? onOpenChanges : undefined}
            disabled={!status}
            title={status ? 'Open in Changes' : undefined}
          >
            <FileText size={14} className="icon" aria-hidden="true" />
            <span className="tree-name">{n.name}</span>
            {status && (
              <span className="tree-status mono" data-s={status} aria-label={status === 'A' ? 'Added' : 'Modified'}>
                {status}
              </span>
            )}
          </button>
        </li>
      )
    })

  if (!paths.length) return <div className="empty-block">No files match “{query}”.</div>
  return <ul className="tree">{render(buildTree(paths), 0)}</ul>
}

// ── Dock: Setup, Run e terminais ─────────────────────────────────────────────────────
function useStream(initial: string[] = []) {
  const timers = useRef<number[]>([])
  const [lines, setLines] = useState<string[]>(initial)
  const [running, setRunning] = useState(false)
  const stop = () => {
    timers.current.forEach(window.clearTimeout)
    timers.current = []
  }
  useEffect(() => stop, [])
  const play = (all: string[], keepRunning: boolean) => {
    stop()
    setLines([])
    setRunning(true)
    all.forEach((l, i) => {
      timers.current.push(window.setTimeout(() => setLines((x) => [...x, l]), 350 * (i + 1)))
    })
    if (!keepRunning) timers.current.push(window.setTimeout(() => setRunning(false), 350 * (all.length + 1)))
  }
  const halt = (extra?: string) => {
    stop()
    if (extra) setLines((x) => [...x, extra])
    setRunning(false)
  }
  return { lines, running, play, halt }
}

function SetupPane({ workspace }: { workspace: Workspace }) {
  const { state } = useStore()
  const script = repoScripts[workspace.repoId]
  const command = state.settings.repos[workspace.repoId]?.setup ?? script.setup
  const s = useStream(script.setupLog)
  return (
    <div className="script-pane">
      <div className="script-head">
        <code>$ {command}</code>
        <button className="btn btn--sm" disabled={s.running} onClick={() => s.play(script.setupLog, false)}>
          <RotateCcw size={14} className="icon" aria-hidden="true" />
          Run again
        </button>
      </div>
      {s.lines.map((l, i) => (
        <div key={i} className="line">
          {l}
        </div>
      ))}
      {!s.running && s.lines.length > 0 && <div className="line dim">Finished with exit code 0</div>}
    </div>
  )
}

function RunPane({ workspace }: { workspace: Workspace }) {
  const { state } = useStore()
  const script = repoScripts[workspace.repoId]
  const command = state.settings.repos[workspace.repoId]?.run ?? script.run
  const s = useStream()
  return (
    <div className="script-pane">
      <div className="script-head">
        <code>$ {command}</code>
        {s.running ? (
          <button className="btn btn--sm" onClick={() => s.halt('^C  stopped')}>
            <Square size={14} className="icon" aria-hidden="true" />
            Stop
          </button>
        ) : (
          <button className="btn btn--sm btn--primary" onClick={() => s.play(script.runLog, true)}>
            <Play size={14} className="icon" aria-hidden="true" />
            Run
          </button>
        )}
      </div>
      {!s.lines.length && <div className="line dim">Not running. The run script starts your app in this worktree.</div>}
      {s.lines.map((l, i) => (
        <div key={i} className="line">
          {l}
        </div>
      ))}
    </div>
  )
}

function Dock({ workspace }: { workspace: Workspace }) {
  const [tab, setTab] = useState<DockTab>('term-1')
  const [terms, setTerms] = useState([1])
  const [collapsed, setCollapsed] = useState(false)
  const [height, setHeight] = useState(300)
  const dragging = useRef<{ y: number; h: number } | null>(null)

  const onDown = (e: ReactPointerEvent) => {
    dragging.current = { y: e.clientY, h: height }
    ;(e.target as HTMLElement).setPointerCapture(e.pointerId)
  }
  const onMove = (e: ReactPointerEvent) => {
    if (!dragging.current) return
    const next = dragging.current.h + (dragging.current.y - e.clientY)
    setHeight(Math.max(140, Math.min(next, window.innerHeight - 280)))
  }
  const onUp = () => {
    dragging.current = null
  }

  const addTerm = () => {
    const id = Math.max(...terms) + 1
    setTerms([...terms, id])
    setTab(`term-${id}`)
    setCollapsed(false)
  }

  const tabs: { id: DockTab; label: string }[] = [
    { id: 'setup', label: 'Setup' },
    { id: 'run', label: 'Run' },
    ...terms.map((t) => ({ id: `term-${t}` as DockTab, label: t === 1 ? 'Terminal' : `Terminal ${t}` })),
  ]

  return (
    <section
      className="dock"
      data-collapsed={collapsed}
      style={collapsed ? undefined : { height }}
      aria-label="Scripts and terminal"
    >
      {!collapsed && (
        <div
          className="dock-handle"
          role="separator"
          aria-orientation="horizontal"
          aria-label="Resize terminal"
          onPointerDown={onDown}
          onPointerMove={onMove}
          onPointerUp={onUp}
        />
      )}
      <div className="dock-tabs">
        <button
          className="icon-btn"
          aria-label={collapsed ? 'Expand panel' : 'Collapse panel'}
          onClick={() => setCollapsed(!collapsed)}
        >
          {collapsed ? (
            <ChevronUp size={16} className="icon" aria-hidden="true" />
          ) : (
            <ChevronDown size={16} className="icon" aria-hidden="true" />
          )}
        </button>
        <div className="tabs" role="tablist" aria-label="Scripts and terminals">
          {tabs.map((t) => (
            <button
              key={t.id}
              role="tab"
              className="tab"
              aria-selected={tab === t.id}
              onClick={() => {
                setTab(t.id)
                setCollapsed(false)
              }}
            >
              {t.label}
            </button>
          ))}
        </div>
        <button className="icon-btn dock-add" aria-label="New terminal" onClick={addTerm}>
          <Plus size={16} className="icon" aria-hidden="true" />
        </button>
      </div>
      {!collapsed && (
        <div className="dock-body">
          <div hidden={tab !== 'setup'}>
            <SetupPane workspace={workspace} />
          </div>
          <div hidden={tab !== 'run'}>
            <RunPane workspace={workspace} />
          </div>
          {terms.map((t) => (
            <div key={t} hidden={tab !== `term-${t}`} style={{ minHeight: '100%' }}>
              <TerminalPanel workspace={workspace} />
            </div>
          ))}
        </div>
      )}
    </section>
  )
}

// ── Painel completo ──────────────────────────────────────────────────────────────────
export function ReviewSidebar({ workspace }: { workspace: Workspace }) {
  const { state, actions } = useStore()
  const files = diffs[workspace.id] ?? []
  const hasArtifacts = (artifacts[workspace.id] ?? []).length > 0
  const [tab, setTab] = useState<UpperTab>(hasArtifacts ? 'artifacts' : 'changes')
  const [searching, setSearching] = useState(false)
  const [query, setQuery] = useState('')

  const sessionId = state.activeSession[workspace.id] ?? workspace.sessionIds[0]
  const session = sessionId ? state.sessions[sessionId] : undefined
  const canReview = files.length > 0 && session?.state !== 'running'

  const review = () => {
    actions.send(
      workspace.id,
      sessionId,
      'Review the changes in this workspace. Look for bugs, missing tests and risky edge cases, and list them by severity.',
    )
    actions.setPane('chat')
  }

  const tabs: { id: UpperTab; label: string; count?: number }[] = [
    { id: 'artifacts', label: 'Artifacts' },
    { id: 'files', label: 'All files' },
    { id: 'changes', label: 'Changes', count: files.length },
  ]

  return (
    <aside className="right-pane" aria-label="Workspace files and terminal" data-has-changes={files.length > 0}>
      <div className="rp-top">
        <PrButton workspace={workspace} changes={files.length} />
      </div>

      <section className="upper">
        <div className="upper-tabs">
          <div className="tabs" role="tablist" aria-label="Workspace views">
            {tabs.map((t) => (
              <button
                key={t.id}
                role="tab"
                className="tab"
                aria-selected={tab === t.id}
                onClick={() => setTab(t.id)}
              >
                {t.label}
                {t.count !== undefined && <span className="count">{t.count}</span>}
              </button>
            ))}
          </div>
          <div className="upper-actions">
            <button className="btn btn--sm btn--text review" disabled={!canReview} onClick={review}>
              <Eye size={14} className="icon" aria-hidden="true" />
              Review
            </button>
            <button
              className="icon-btn"
              aria-label="Filter files"
              aria-pressed={searching}
              onClick={() => {
                setSearching(!searching)
                if (searching) setQuery('')
              }}
            >
              <Search size={16} className="icon" aria-hidden="true" />
            </button>
          </div>
        </div>

        {searching && (
          <div className="filter-row">
            <label>
              <span className="sr-only">Filter files</span>
              <input
                autoFocus
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Filter files by path…"
                spellCheck={false}
              />
            </label>
          </div>
        )}

        <div className="upper-body">
          {tab === 'artifacts' && <ArtifactsView workspace={workspace} onOpenChanges={() => setTab('changes')} />}
          {tab === 'files' && <FilesView workspace={workspace} query={query} onOpenChanges={() => setTab('changes')} />}
          {tab === 'changes' && <ChangesPanel workspace={workspace} query={query} />}
        </div>
      </section>

      <Dock workspace={workspace} />
    </aside>
  )
}
