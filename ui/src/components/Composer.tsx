// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useRef, useState, type ClipboardEvent, type DragEvent, type KeyboardEvent } from 'react'
import {
  ArrowUp,
  Blocks,
  Check,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  CircleAlert,
  FileText,
  ListChecks,
  Map,
  Paperclip,
  Plus,
  Search,
  Square,
  X,
  Zap,
} from 'lucide-react'
import { sessionsOf } from '../state/derive'
import { updateDraft, useMessageDraft, type Attached } from '../state/drafts'
import { useStore } from '../state/ctx'
import { EFFORTS, MODELS, MODES, plural } from '../state/format'
import type { Draft, Handoff } from '../state/store'
import { mcpOf, usageOf, type McpServer } from '../state/usage'
import type { PermissionMode, Session } from '../types'
import { Popover } from './Popover'

/** O mesmo limite do daemon. */
const MAX_ATTACHMENT = 10 * 1024 * 1024
const MOD = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl+'

/** Avisos já levados ao rascunho: o efeito pode rodar duas vezes. */
const received = new WeakSet<Handoff>()

const attach = (file: File): Attached => ({
  id: crypto.randomUUID(),
  file,
  preview: file.type.startsWith('image/') ? URL.createObjectURL(file) : null,
})
const release = (list: Attached[]) => list.forEach((a) => a.preview && URL.revokeObjectURL(a.preview))

function ModelPicker({
  model,
  effort,
  onModel,
  onEffort,
}: {
  model: string
  effort: string
  onModel: (model: string) => void
  onEffort: (effort: string) => void
}) {
  const models = MODELS.some((m) => m.value === model) ? MODELS : [...MODELS, { value: model, label: model }]
  const current = models.find((m) => m.value === model)!
  const effortLabel = EFFORTS.find((e) => e.value === effort)?.label ?? effort

  return (
    <Popover
      label="Model and effort"
      className="model-trigger"
      align="left"
      trigger={
        <>
          <span>{current.label}</span>
          {effort && <span className="faint">{effortLabel}</span>}
          <ChevronDown size={14} className="icon faint" aria-hidden="true" />
        </>
      }
    >
      {(close) => (
        <ModelMenu
          models={models}
          model={model}
          effort={effort}
          effortLabel={effortLabel}
          onModel={(value) => {
            onModel(value)
            close()
          }}
          onEffort={(value) => {
            onEffort(value)
            close()
          }}
        />
      )}
    </Popover>
  )
}

/** Montado a cada abertura: a busca começa vazia. */
function ModelMenu({
  models,
  model,
  effort,
  effortLabel,
  onModel,
  onEffort,
}: {
  models: { value: string; label: string }[]
  model: string
  effort: string
  effortLabel: string
  onModel: (model: string) => void
  onEffort: (effort: string) => void
}) {
  const [query, setQuery] = useState('')
  const [efforts, setEfforts] = useState(false)
  const found = models.filter((m) => m.label.toLowerCase().includes(query.trim().toLowerCase()))

  if (efforts)
    return (
      <div className="menu-list">
        <button type="button" className="menu-row menu-back" autoFocus onClick={() => setEfforts(false)}>
          <ChevronLeft size={14} className="icon" aria-hidden="true" />
          <span className="menu-label">Effort</span>
        </button>
        <hr />
        {EFFORTS.map((o) => (
          <button
            key={o.value}
            type="button"
            className="menu-row"
            aria-pressed={effort === o.value}
            onClick={() => onEffort(o.value)}
          >
            <span className="menu-label">{o.label}</span>
            {effort === o.value && <Check size={14} className="icon" aria-hidden="true" />}
          </button>
        ))}
      </div>
    )

  return (
    <div className="menu-list">
      <label className="menu-search">
        <Search size={14} className="icon faint" aria-hidden="true" />
        <span className="sr-only">Search models</span>
        <input
          value={query}
          autoFocus
          placeholder="Search models"
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && found[0]) onModel(found[0].value)
          }}
        />
      </label>
      <hr />
      {found.map((m) => (
        <button
          key={m.value}
          type="button"
          className="menu-row"
          aria-pressed={model === m.value}
          onClick={() => onModel(m.value)}
        >
          <span className="menu-label">{m.label}</span>
          {model === m.value && <Check size={14} className="icon" aria-hidden="true" />}
        </button>
      ))}
      {!found.length && <p className="menu-empty">No model matches.</p>}
      <hr />
      <button type="button" className="menu-row" onClick={() => setEfforts(true)}>
        <span className="menu-label">Effort</span>
        <span className="faint">{effort ? effortLabel : 'Default'}</span>
        <ChevronRight size={14} className="icon faint" aria-hidden="true" />
      </button>
    </div>
  )
}

const MCP_STATUS: Record<string, string> = {
  'needs-auth': 'Needs auth',
  pending: 'Connecting',
  failed: 'Failed',
  disabled: 'Disabled',
}

function McpList({ servers }: { servers: McpServer[] | null }) {
  return (
    <div className="menu-list mcp-list">
      <h3>MCPs</h3>
      {!servers && <p className="menu-empty">Listed after the first turn of a session.</p>}
      {servers?.length === 0 && <p className="menu-empty">Claude Code has no MCP servers here.</p>}
      {!!servers?.length && (
        <ul>
          {servers.map((m) => (
            <li key={m.name}>
              <span className="mcp-initial" aria-hidden="true">
                {m.name[0]?.toUpperCase()}
              </span>
              <span className="menu-label" title={m.name}>
                {m.name}
              </span>
              {m.status === 'connected' ? (
                <>
                  <span className="faint">{plural(m.tools, 'tool')}</span>
                  <Check size={14} className="icon" stroke="var(--positive)" aria-label="Connected" role="img" />
                </>
              ) : (
                <>
                  <span className="faint">{MCP_STATUS[m.status] ?? m.status}</span>
                  <CircleAlert
                    size={14}
                    className="icon"
                    stroke={m.status === 'failed' ? 'var(--negative)' : 'var(--warning)'}
                    aria-hidden="true"
                  />
                </>
              )}
            </li>
          ))}
        </ul>
      )}
      {!!servers?.length && <p className="menu-note">As of the start of the last turn.</p>}
    </div>
  )
}

/** Anel com o quanto do contexto está ocupado. */
function ContextRing({ used }: { used: number | null }) {
  const length = 2 * Math.PI * 6
  const fill = Math.min(1, used ?? 0)
  return (
    <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true" fill="none" strokeWidth="2">
      <circle cx="9" cy="9" r="6" stroke="var(--control)" />
      {fill > 0 && (
        <circle
          cx="9"
          cy="9"
          r="6"
          stroke={fill >= 0.9 ? 'var(--negative)' : 'var(--muted)'}
          strokeDasharray={`${fill * length} ${length}`}
          transform="rotate(-90 9 9)"
        />
      )}
    </svg>
  )
}

export function Composer({ workspaceId, session }: { workspaceId: string; session: Session | undefined }) {
  const { state, actions } = useStore()
  const { text, files } = useMessageDraft(workspaceId)
  const setText = (value: string) => updateDraft(workspaceId, () => ({ text: value }))
  const [rejected, setRejected] = useState<string | null>(null)
  const [sending, setSending] = useState(false)
  const picker = useRef<HTMLInputElement>(null)
  const input = useRef<HTMLTextAreaElement>(null)
  // Antes da primeira mensagem não há sessão: modelo e modo ficam aqui.
  const [draft, setDraft] = useState<Draft>(() => ({
    model: state.settings.defaultModel,
    permissionMode: state.settings.defaultMode,
    effort: state.settings.defaultEffort,
  }))
  const busy = session?.state === 'running' || session?.state === 'waiting_for_user'
  const model = session ? (session.model ?? '') : draft.model
  const mode = session?.permissionMode ?? draft.permissionMode
  const effort = session ? (session.effort ?? '') : draft.effort

  const { context } = usageOf(session?.id, state.events)
  const used = context ? context.tokens / context.window : null
  const servers = mcpOf(
    session?.id,
    sessionsOf(workspaceId, state.sessions).map((s) => s.id),
    state.events,
  )

  // Um aviso que o app deixou para a próxima mensagem (ex.: depois do Continue).
  const handoff = state.handoff[workspaceId]
  useEffect(() => {
    if (!handoff || received.has(handoff)) return
    received.add(handoff)
    updateDraft(workspaceId, (d) => ({
      text: d.text || (handoff.text ?? ''),
      files: [...d.files, ...handoff.files.map(attach)],
    }))
    if (handoff.text) input.current?.focus()
    actions.takeHandoff(workspaceId)
  }, [handoff, workspaceId, actions])

  const add = (list: File[]) => {
    const big = list.filter((f) => f.size > MAX_ATTACHMENT)
    setRejected(big.length ? `${big.map((f) => f.name).join(', ')}: larger than 10 MB, not attached.` : null)
    const ok = list.filter((f) => f.size <= MAX_ATTACHMENT).map(attach)
    updateDraft(workspaceId, (d) => ({ files: [...d.files, ...ok] }))
  }
  const remove = (gone: Attached) => {
    release([gone])
    updateDraft(workspaceId, (d) => ({ files: d.files.filter((a) => a.id !== gone.id) }))
  }

  const setMode = (value: PermissionMode) => {
    if (session) actions.setMode(session.id, value)
    else setDraft({ ...draft, permissionMode: value })
  }
  const toggle = (value: PermissionMode) => setMode(mode === value ? 'ask' : value)

  const canSend = (!!text.trim() || !!files.length) && !busy && !sending
  const submit = () => {
    if (!canSend) return
    const value = text.trim()
    const sentFiles = files
    setSending(true)
    updateDraft(workspaceId, () => ({ text: '', files: [] }))
    setRejected(null)
    const uploads = sentFiles.map((a) => a.file)
    void actions.send(workspaceId, session?.id, value, draft, uploads).then((sent) => {
      setSending(false)
      if (sent) return release(sentFiles)
      updateDraft(workspaceId, (d) => ({ text: d.text || value, files: [...sentFiles, ...d.files] }))
    })
  }

  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === 'Tab' && e.shiftKey) {
      e.preventDefault()
      toggle('plan')
      return
    }
    if (e.key.toLowerCase() === 'u' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault()
      picker.current?.click()
      return
    }
    if (e.key !== 'Enter' || e.shiftKey || e.nativeEvent.isComposing) return
    if (state.settings.sendKey === 'mod-enter' && !(e.metaKey || e.ctrlKey)) return
    e.preventDefault()
    submit()
  }
  const onPaste = (e: ClipboardEvent) => {
    if (!e.clipboardData.files.length) return
    e.preventDefault()
    add([...e.clipboardData.files])
  }
  const onDrop = (e: DragEvent) => {
    if (!e.dataTransfer.files.length) return
    e.preventDefault()
    add([...e.dataTransfer.files])
  }

  return (
    <div
      className="composer"
      onDragOver={(e) => e.dataTransfer.types.includes('Files') && e.preventDefault()}
      onDrop={onDrop}
    >
      <label>
        <span className="sr-only">Message to Claude</span>
        <textarea
          ref={input}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={onKey}
          onPaste={onPaste}
          placeholder={
            session?.state === 'waiting_for_user'
              ? 'Answer the request above, or press Stop to redirect Claude…'
              : 'What do you want to work on?'
          }
        />
      </label>

      {!!files.length && (
        <ul className="attachments" aria-label="Attachments">
          {files.map((a) => (
            <li key={a.id} title={a.file.name}>
              {a.preview ? (
                <img src={a.preview} alt={a.file.name} />
              ) : (
                <span className="attachment-file">
                  <FileText size={16} className="icon" aria-hidden="true" />
                  <span>{a.file.name}</span>
                </span>
              )}
              <button type="button" aria-label={`Remove ${a.file.name}`} onClick={() => remove(a)}>
                <X size={12} className="icon" aria-hidden="true" />
              </button>
            </li>
          ))}
        </ul>
      )}
      {rejected && <p className="form-error composer-error">{rejected}</p>}

      <div className="composer-bar">
        <div className="composer-left">
          <ModelPicker
            model={model}
            effort={effort}
            onModel={(v) => (session ? actions.setModel(session.id, v) : setDraft({ ...draft, model: v }))}
            onEffort={(v) => (session ? actions.setEffort(session.id, v) : setDraft({ ...draft, effort: v }))}
          />
          {mode !== 'ask' && (
            <button
              type="button"
              className="mode-chip"
              title="Back to asking before each action"
              onClick={() => setMode('ask')}
            >
              {MODES.find((m) => m.value === mode)?.label}
              <X size={12} className="icon" aria-hidden="true" />
            </button>
          )}
        </div>

        <div className="composer-right">
          <Popover label="MCP servers" trigger={<Blocks size={18} className="icon" aria-hidden="true" />}>
            {() => <McpList servers={servers} />}
          </Popover>
          <button
            type="button"
            className="composer-icon"
            aria-label="Context and usage"
            title={used === null ? 'Context and usage' : `Context ${Math.round(used * 100)}% used`}
            aria-pressed={state.settings.showUsage}
            onClick={() => actions.setSettings({ showUsage: !state.settings.showUsage })}
          >
            <ContextRing used={used} />
          </button>
          <Popover label="Add" trigger={<Plus size={18} className="icon" aria-hidden="true" />}>
            {(close) => (
              <div className="menu-list">
                {(
                  [
                    { value: 'plan', label: 'Plan mode', icon: Map, hint: '⇧Tab' },
                    { value: 'accept-edits', label: 'Accept edits', icon: ListChecks, hint: '' },
                    { value: 'auto', label: 'Auto (runs without asking)', icon: Zap, hint: '' },
                  ] as const
                ).map((o) => (
                  <button
                    key={o.value}
                    type="button"
                    className="menu-row"
                    aria-pressed={mode === o.value}
                    onClick={() => {
                      toggle(o.value)
                      close()
                    }}
                  >
                    <o.icon size={16} className="icon" aria-hidden="true" />
                    <span className="menu-label">{o.label}</span>
                    {mode === o.value && <Check size={14} className="icon" aria-hidden="true" />}
                    {mode !== o.value && o.hint && <kbd>{o.hint}</kbd>}
                  </button>
                ))}
                <button
                  type="button"
                  className="menu-row"
                  onClick={() => {
                    picker.current?.click()
                    close()
                  }}
                >
                  <Paperclip size={16} className="icon" aria-hidden="true" />
                  <span className="menu-label">Add attachment</span>
                  <kbd>{MOD}U</kbd>
                </button>
              </div>
            )}
          </Popover>
          <input
            ref={picker}
            type="file"
            multiple
            hidden
            onChange={(e) => {
              add([...(e.target.files ?? [])])
              e.target.value = ''
            }}
          />
          {busy ? (
            <button
              type="button"
              className="send-btn"
              aria-label="Stop"
              title="Stop"
              onClick={() => session && actions.stop(session.id)}
            >
              <Square size={14} className="icon" fill="currentColor" aria-hidden="true" />
            </button>
          ) : (
            <button
              type="button"
              className="send-btn"
              aria-label="Send"
              title="Send"
              disabled={!canSend}
              onClick={submit}
            >
              <ArrowUp size={18} className="icon" aria-hidden="true" />
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
