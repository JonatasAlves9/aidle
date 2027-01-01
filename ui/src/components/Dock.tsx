// SPDX-License-Identifier: AGPL-3.0-or-later
// Parte de baixo do painel direito: Setup, Run e os terminais do workspace.
import { lazy, Suspense, useCallback, useEffect, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { ChevronDown, ChevronUp, Play, Plus, RotateCcw, ScrollText, Square, X } from 'lucide-react'
import { terminals } from '../api/client'
import { mobileUi } from '../api/connection'
import type { TerminalDto } from '../api/generated/TerminalDto'
import { useStore } from '../state/ctx'
import { message } from '../state/format'
import type { Workspace } from '../types'
import { needsApproval, useRepoConfig } from '../state/repoConfig'
import { Popover } from './Popover'
import { ApproveConfig } from './RepoConfig'

// O xterm é grande: só é carregado quando um terminal aparece.
const TerminalView = lazy(() => import('./TerminalView').then((m) => ({ default: m.TerminalView })))

const KEY = 'aidle-dock'
type Layout = { height: number; collapsed: boolean }

function loadLayout(): Layout {
  try {
    return { height: 300, collapsed: mobileUi, ...(JSON.parse(localStorage.getItem(KEY) ?? '{}') as Partial<Layout>) }
  } catch {
    return { height: 300, collapsed: mobileUi }
  }
}

/** Um primeiro shell por workspace, mesmo se o efeito rodar duas vezes. */
const opening = new Map<string, Promise<TerminalDto>>()
function firstShell(workspaceId: string) {
  let pending = opening.get(workspaceId)
  if (!pending) {
    pending = terminals.create(workspaceId, 'shell').finally(() => opening.delete(workspaceId))
    opening.set(workspaceId, pending)
  }
  return pending
}

function ScriptPane({
  kind,
  name,
  active,
  workspace,
  terminal,
  onStart,
  onStop,
  onExit,
}: {
  kind: 'setup' | 'run' | 'script'
  /** Só em `script`. */
  name?: string
  active: boolean
  workspace: Workspace
  terminal: TerminalDto | undefined
  onStart: () => void
  onStop: () => void
  onExit: () => void
}) {
  const { state, actions } = useStore()
  const repo = state.repositories.find((r) => r.id === workspace.repositoryId)
  // `repo` nas dependências: salvar os scripts em Settings atualiza o que aparece aqui.
  const { config, error, trust } = useRepoConfig(workspace.id, `${active} ${JSON.stringify(repo)}`)
  const script = (
    kind === 'script'
      ? config?.namedScripts.find((s) => s.name.toLowerCase() === name?.toLowerCase())?.command
      : kind === 'run'
        ? config?.runScript
        : config?.setupScript
  )?.trim()
  const what = kind === 'script' ? `script “${name}”` : `${kind} script`
  const [log, setLog] = useState<string | null>(null)
  useEffect(() => {
    if (kind === 'setup') terminals.setupLog(workspace.id).then((r) => setLog(r.log), () => setLog(null))
  }, [kind, workspace.id])

  if (!terminal && needsApproval(config))
    return (
      <div className="script-pane">
        <ApproveConfig file={config.file} label="Approve" onApprove={() => trust(config.file)} />
        {error && <p className="form-error">{error}</p>}
      </div>
    )

  if (!terminal && config?.error)
    return (
      <div className="script-pane">
        <p className="form-error">{config.error}</p>
      </div>
    )

  if (!config && !terminal) return <div className="script-pane">{error && <p className="form-error">{error}</p>}</div>

  if (!script && !terminal)
    return (
      <div className="script-pane">
        <p className="line dim">
          This repository has no {what}.{' '}
          <button className="link" onClick={() => actions.go({ name: 'settings', section: `repo:${workspace.repositoryId}` })}>
            Add one in settings
          </button>
        </p>
      </div>
    )

  return (
    <>
      <div className="script-head">
        <code title={script}>$ {script?.split('\n').join('; ')}</code>
        {terminal?.running ? (
          <button className="btn btn--sm" onClick={onStop}>
            <Square size={14} className="icon" aria-hidden="true" />
            Stop
          </button>
        ) : (
          <button className={`btn btn--sm${kind === 'run' ? ' btn--primary' : ''}`} disabled={!script} onClick={onStart}>
            {kind === 'run' ? (
              <Play size={14} className="icon" aria-hidden="true" />
            ) : (
              <RotateCcw size={14} className="icon" aria-hidden="true" />
            )}
            {kind === 'run' ? 'Run' : 'Run again'}
          </button>
        )}
      </div>
      {terminal ? (
        <TerminalView key={terminal.id} terminalId={terminal.id} onExit={onExit} />
      ) : (
        <div className="script-pane">
          {kind === 'run' && <p className="line dim">Not running. The run script starts your app in this worktree.</p>}
          {kind === 'setup' && <pre className="script-log">{log ?? 'No output from the setup of this workspace.'}</pre>}
        </div>
      )}
    </>
  )
}

export function Dock({ workspace }: { workspace: Workspace }) {
  const { state, actions } = useStore()
  const repo = state.repositories.find((r) => r.id === workspace.repositoryId)
  // Para o menu de scripts: salvar em Settings atualiza a lista aqui.
  const { config } = useRepoConfig(workspace.id, JSON.stringify(repo))
  const [list, setList] = useState<TerminalDto[] | null>(null)
  const [tab, setTab] = useState<string>('shell')
  const [layout, setLayout] = useState(loadLayout)
  const [error, setError] = useState<string | null>(null)
  /** Abas já mostradas: o xterm só é criado visível, e depois fica. */
  const [seen, setSeen] = useState<Record<string, boolean>>({})
  const fail = useCallback((e: unknown) => setError(message(e)), [])

  const save = (patch: Partial<Layout>) => {
    const next = { ...layout, ...patch }
    setLayout(next)
    try {
      localStorage.setItem(KEY, JSON.stringify(next))
    } catch {
      /* sem storage: vale só agora */
    }
  }
  const reload = useCallback(() => terminals.list(workspace.id).then(setList, fail), [workspace.id, fail])
  useEffect(() => void reload(), [reload])

  const shells = (list ?? []).filter((t) => t.kind === 'shell')
  const needsShell = list !== null && !shells.length && !layout.collapsed && tab === 'shell' && !error
  useEffect(() => {
    if (needsShell) firstShell(workspace.id).then(reload, fail)
  }, [needsShell, workspace.id, reload, fail])

  // 'shell' quer dizer "o primeiro terminal".
  const current = tab === 'shell' ? (shells[0]?.id ?? 'shell') : tab
  if (!layout.collapsed && !seen[current]) setSeen({ ...seen, [current]: true })

  const open = (id: string) => {
    setTab(id)
    save({ collapsed: false })
  }
  const start = (kind: TerminalDto['kind'], name?: string) => {
    setError(null)
    terminals.create(workspace.id, kind, name).then((t) => {
      void reload()
      open(kind === 'shell' ? t.id : kind === 'script' ? `script:${t.name}` : kind)
    }, fail)
  }
  /** `tabId` é o da aba; `terminalId`, o do terminal que ela mostra (são o mesmo nos shells). */
  const close = (terminalId: string, tabId: string) => {
    terminals.remove(terminalId).then(reload, fail)
    // Fechar o último terminal não abre outro sozinho: sobra a aba Run.
    if (current === tabId) setTab(shells.find((t) => t.id !== terminalId)?.id ?? 'run')
  }

  const drag = (e: ReactPointerEvent) => {
    const from = { y: e.clientY, height: layout.height }
    const move = (m: PointerEvent) =>
      save({ height: Math.max(140, Math.min(from.height + from.y - m.clientY, window.innerHeight - 280)) })
    const up = () => {
      window.removeEventListener('pointermove', move)
      window.removeEventListener('pointerup', up)
    }
    window.addEventListener('pointermove', move)
    window.addEventListener('pointerup', up)
  }

  const scripts = (list ?? []).filter((t) => t.kind === 'script')
  const tabs: { id: string; label: string; terminalId?: string }[] = [
    { id: 'setup', label: 'Setup' },
    { id: 'run', label: 'Run' },
    // um por script já iniciado, com o nome que você deu
    ...scripts.map((t) => ({ id: `script:${t.name}`, label: t.name ?? 'Script', terminalId: t.id })),
    ...(shells.length
      ? shells.map((t, i) => ({ id: t.id, label: i === 0 ? 'Terminal' : `Terminal ${i + 1}`, terminalId: t.id }))
      : [{ id: 'shell', label: 'Terminal' }]),
  ]

  return (
    <section
      className="dock"
      data-collapsed={layout.collapsed}
      style={layout.collapsed ? undefined : { height: layout.height }}
      aria-label="Scripts and terminal"
    >
      {!layout.collapsed && (
        <div
          className="dock-handle"
          role="separator"
          aria-orientation="horizontal"
          aria-label="Resize terminal"
          onPointerDown={drag}
        />
      )}
      <div className="dock-tabs">
        <button
          className="icon-btn"
          aria-label={layout.collapsed ? 'Expand panel' : 'Collapse panel'}
          onClick={() => save({ collapsed: !layout.collapsed })}
        >
          {layout.collapsed ? (
            <ChevronUp size={16} className="icon" aria-hidden="true" />
          ) : (
            <ChevronDown size={16} className="icon" aria-hidden="true" />
          )}
        </button>
        <div className="tabs" role="tablist" aria-label="Scripts and terminals">
          {tabs.map((t) => (
            <span key={t.id} className="tab-wrap">
              <button role="tab" className="tab" aria-selected={current === t.id} onClick={() => open(t.id)}>
                {t.label}
              </button>
              {t.terminalId && (
                <button
                  className="tab-close"
                  aria-label={`Close ${t.label}`}
                  title="Close terminal"
                  onClick={() => close(t.terminalId!, t.id)}
                >
                  <X size={12} className="icon" aria-hidden="true" />
                </button>
              )}
            </span>
          ))}
        </div>
        <Popover
          label="Run a script"
          className="icon-btn dock-add"
          trigger={<ScrollText size={16} className="icon" aria-hidden="true" />}
        >
          {(closeMenu) => (
            <div className="menu-list">
              {config?.namedScripts.map((s) => (
                <button
                  key={s.name}
                  className="menu-row script-row"
                  title={s.command}
                  onClick={() => {
                    closeMenu()
                    start('script', s.name)
                  }}
                >
                  <Play size={14} className="icon" aria-hidden="true" />
                  <span className="menu-label">{s.name}</span>
                </button>
              ))}
              {config && !config.namedScripts.length && <p className="menu-note">No scripts yet.</p>}
              <button
                className="menu-row"
                onClick={() => {
                  closeMenu()
                  actions.go({ name: 'settings', section: `repo:${workspace.repositoryId}` })
                }}
              >
                <Plus size={14} className="icon" aria-hidden="true" />
                <span className="menu-label">Add or edit scripts…</span>
              </button>
            </div>
          )}
        </Popover>
        <button className="icon-btn dock-add" aria-label="New terminal" title="New terminal" onClick={() => start('shell')}>
          <Plus size={16} className="icon" aria-hidden="true" />
        </button>
      </div>
      {error && !layout.collapsed && <p className="form-error dock-error">{error}</p>}
      <div className="dock-body" hidden={layout.collapsed}>
        <Suspense fallback={null}>
        {(['setup', 'run'] as const).map(
          (kind) =>
            seen[kind] && (
              <div key={kind} hidden={current !== kind}>
                <ScriptPane
                  kind={kind}
                  active={current === kind}
                  workspace={workspace}
                  terminal={list?.find((t) => t.kind === kind)}
                  onStart={() => start(kind)}
                  onStop={() => {
                    const running = list?.find((t) => t.kind === kind)
                    if (running) terminals.stop(running.id).catch(fail)
                  }}
                  onExit={() => void reload()}
                />
              </div>
            ),
        )}
        {scripts.map(
          (t) =>
            seen[`script:${t.name}`] && (
              <div key={t.id} hidden={current !== `script:${t.name}`}>
                <ScriptPane
                  kind="script"
                  name={t.name ?? undefined}
                  active={current === `script:${t.name}`}
                  workspace={workspace}
                  terminal={t}
                  onStart={() => start('script', t.name ?? undefined)}
                  onStop={() => terminals.stop(t.id).catch(fail)}
                  onExit={() => void reload()}
                />
              </div>
            ),
        )}
        {shells.map(
          (t) =>
            seen[t.id] && (
              <div key={t.id} hidden={current !== t.id}>
                <TerminalView terminalId={t.id} onExit={() => void reload()} />
              </div>
            ),
        )}
        </Suspense>
      </div>
    </section>
  )
}
