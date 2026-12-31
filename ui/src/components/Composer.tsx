// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useLayoutEffect, useRef, useState, type ClipboardEvent, type DragEvent, type KeyboardEvent } from 'react'
import {
  ArrowUp,
  Blocks,
  Check,
  ChevronDown,
  ChevronLeft,
  AtSign,
  ChevronRight,
  FileText,
  ListChecks,
  Map,
  Paperclip,
  Plus,
  Search,
  SendHorizontal,
  Slash,
  Square,
  X,
  Zap,
} from 'lucide-react'
import { worktree } from '../api/client'
import { splitAttachments } from '../state/attachments'
import { isFromDaemon } from '../state/chat'
import { loadCatalog, useCatalog } from '../state/catalog'
import { updateDraft, useMessageDraft, type Attached } from '../state/drafts'
import { useStore } from '../state/ctx'
import { dequeue, enqueue, promote, requeue, useQueue, type Queued } from '../state/queue'
import { EFFORTS, MODELS, MODES } from '../state/format'
import type { Draft, Handoff } from '../state/store'
import { apply, optionId, suggestionsFor, triggerAt, type Suggestion } from '../state/suggest'
import { usageOf } from '../state/usage'
import { useLoad } from '../state/useWorktree'
import type { PermissionMode, Session } from '../types'
import { McpMenu } from './Mcp'
import { Popover } from './Popover'
import { Suggestions } from './Suggestions'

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

export function Composer({
  workspaceId,
  session,
  conductor,
}: {
  workspaceId: string
  session: Session | undefined
  /** Na conversa do conductor não há anexos, menções, MCP nem troca de modo (o daemon o trava). */
  conductor?: string
}) {
  const { state, actions } = useStore()
  const { text, files } = useMessageDraft(workspaceId)
  const setText = (value: string) => updateDraft(workspaceId, () => ({ text: value }))
  const [caret, setCaret] = useState(text.length)
  const [focused, setFocused] = useState(false)
  const [active, setActive] = useState(0)
  /** O `/` ou `@` cuja lista o Esc fechou. */
  const [dismissed, setDismissed] = useState<string | null>(null)
  /** Qual mensagem anterior a seta para cima trouxe. */
  const [recalled, setRecalled] = useState<number | null>(null)
  const nextCaret = useRef<number | null>(null)
  const [rejected, setRejected] = useState<string | null>(null)
  /** Uma mensagem está a caminho; a próxima espera. */
  const sending = useRef(false)
  /** Por que a fila não anda sozinha: o usuário parou o Claude, ou uma mensagem não saiu (sem laço de erro). */
  const [held, setHeld] = useState<'stopped' | 'failed' | null>(null)
  /** Enviada, mas o Claude ainda não mostrou que começou: a próxima espera, no máximo alguns segundos. */
  const starting = useRef(false)
  const [tick, wake] = useState(0)
  const queue = useQueue(workspaceId)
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

  const { context } = usageOf(session?.id, state.events, state.progress)
  const used = context ? context.tokens / context.window : null

  const catalog = useCatalog(workspaceId)
  const trigger = triggerAt(text, caret)
  const key = trigger && `${trigger.kind}${trigger.from}`
  const open = focused && !!trigger && key !== dismissed && !(conductor && trigger.kind === '@')
  const mentioning = open && trigger.kind === '@'
  const paths = useLoad(workspaceId, String(mentioning), () =>
    mentioning ? worktree.files(workspaceId) : Promise.resolve(null),
  )
  const items = open ? suggestionsFor(trigger, catalog.data, paths.data ?? []) : []
  const selected = Math.min(active, items.length - 1)
  const status = !open
    ? null
    : !catalog.data && catalog.loading
      ? 'Asking Claude Code…'
      : (catalog.error ?? (items.length ? null : 'Nothing matches.'))
  // Um caminho ou uma palavra qualquer não deve deixar um aviso parado sobre a conversa.
  const showList = open && (!!items.length || trigger.kind === '/' || !trigger.query)
  useEffect(() => {
    if (open) loadCatalog(workspaceId)
  }, [open, workspaceId])

  // `/nome ` recém-escolhido: mostra o que o comando espera depois.
  const typed = /^\/(\S+) $/.exec(text)?.[1]
  const argumentHint = catalog.data?.commands.find((c) => c.name === typed)?.argumentHint

  useLayoutEffect(() => {
    const field = input.current
    if (!field) return
    field.style.height = 'auto'
    field.style.height = `${field.scrollHeight}px`
    if (nextCaret.current === null) return
    field.setSelectionRange(nextCaret.current, nextCaret.current)
    nextCaret.current = null
  }, [text])

  /** Escreve no campo pelo app (sugestão, histórico, menu), com o cursor no lugar. */
  const write = (value: string, at = value.length) => {
    nextCaret.current = at
    setText(value)
    setCaret(at)
    setActive(0)
    input.current?.focus()
  }
  const pick = (item: Suggestion) => {
    if (!trigger) return
    const next = apply(text, trigger, item)
    write(next.text, next.caret)
  }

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
    if (conductor) return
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

  const hasContent = !!text.trim() || !!files.length
  const canSend = hasContent
  /** Envia já. Se não saiu, a mensagem volta para onde estava: o campo, ou a frente da fila. */
  const deliver = (item: Queued, fromQueue: boolean) => {
    sending.current = true
    void actions.send(workspaceId, session?.id, item.text, draft, item.files.map((a) => a.file)).then((sent) => {
      sending.current = false
      if (sent) {
        release(item.files)
        // um turno muito curto pode terminar sem a tela ver `busy`: não deixa a fila esperando para sempre
        starting.current = true
        setTimeout(() => {
          starting.current = false
          wake((n) => n + 1)
        }, 3000)
        return
      }
      if (fromQueue) {
        requeue(workspaceId, item)
        setHeld('failed')
      } else {
        updateDraft(workspaceId, (d) => ({ text: d.text || item.text, files: [...item.files, ...d.files] }))
      }
    })
  }
  const submit = () => {
    if (!canSend) return
    const item = { text: text.trim(), files }
    updateDraft(workspaceId, () => ({ text: '', files: [] }))
    setRejected(null)
    // com o Claude ocupado, a mensagem entra na fila em vez de ser recusada
    if (busy || sending.current || starting.current || queue.length) return enqueue(workspaceId, item)
    deliver({ id: crypto.randomUUID(), ...item }, false)
  }

  useEffect(() => {
    if (busy) starting.current = false
  }, [busy])

  // A vez da próxima da fila: quando o Claude termina o que estava fazendo.
  const next = queue[0]
  useEffect(() => {
    if (!next || busy || sending.current || starting.current || held) return
    dequeue(workspaceId, next.id)
    deliver(next, true)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [next, busy, held, tick])

  /** Não espera a vez: interrompe o que o Claude faz e manda esta primeiro. */
  const sendNow = (item: Queued) => {
    promote(workspaceId, item.id)
    starting.current = false
    setHeld(null)
    if (busy && session) actions.stop(session.id)
  }
  const discard = (item: Queued) => {
    release(item.files)
    dequeue(workspaceId, item.id)
    setHeld(null)
  }
  /** Parar o Claude não deve disparar o que estava na fila: ela espera o usuário decidir. */
  const stop = () => {
    if (!session) return
    if (queue.length) setHeld('stopped')
    actions.stop(session.id)
  }

  /** As setas na lista de sugestões. `true` se a tecla já foi usada. */
  const onListKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (!showList || e.nativeEvent.isComposing) return false
    if (e.key === 'Escape') {
      setDismissed(key)
      return true
    }
    if (!items.length) return false
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const step = e.key === 'ArrowDown' ? 1 : -1
      setActive((selected + step + items.length) % items.length)
      return true
    }
    if ((e.key !== 'Enter' && e.key !== 'Tab') || e.shiftKey || e.metaKey || e.ctrlKey) return false
    // o comando já está escrito por inteiro: Enter envia
    if (e.key === 'Enter' && trigger.kind === '/' && items[selected].name === trigger.query) return false
    pick(items[selected])
    return true
  }

  /** Seta para cima num campo vazio traz as mensagens já enviadas nesta sessão. */
  const onHistoryKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.key !== 'ArrowUp' && e.key !== 'ArrowDown') || e.shiftKey || e.altKey || e.metaKey || e.ctrlKey)
      return false
    const sent = ((session && state.events[session.id]) || [])
      .filter((event) => event.type === 'user_message' && !isFromDaemon(event.payload))
      .map((event) => splitAttachments((event.payload as { text?: string }).text ?? '').text)
      .reverse()
    const browsing = recalled !== null && sent[recalled] === text
    const { selectionStart, selectionEnd } = e.currentTarget
    if (e.key === 'ArrowUp') {
      const next = browsing ? recalled + 1 : text ? null : 0
      if (next === null || !sent[next] || text.slice(0, selectionStart).includes('\n')) return false
      setRecalled(next)
      write(sent[next])
      // um comando antigo não deve abrir a lista, que tomaria as setas
      setDismissed(sent[next].startsWith('/') ? '/0' : null)
      return true
    }
    if (!browsing || text.slice(selectionEnd).includes('\n')) return false
    setRecalled(recalled ? recalled - 1 : null)
    write(recalled ? sent[recalled - 1] : '')
    return true
  }

  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (onListKey(e) || onHistoryKey(e)) {
      e.preventDefault()
      e.stopPropagation()
      return
    }
    if (!conductor && e.key === 'Tab' && e.shiftKey) {
      e.preventDefault()
      toggle('plan')
      return
    }
    if (!conductor && e.key.toLowerCase() === 'u' && (e.metaKey || e.ctrlKey)) {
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
    if (conductor || !e.clipboardData.files.length) return
    e.preventDefault()
    add([...e.clipboardData.files])
  }
  const onDrop = (e: DragEvent) => {
    if (conductor || !e.dataTransfer.files.length) return
    e.preventDefault()
    add([...e.dataTransfer.files])
  }

  return (
    <div
      className="composer"
      onDragOver={(e) => !conductor && e.dataTransfer.types.includes('Files') && e.preventDefault()}
      onDrop={onDrop}
    >
      {!!queue.length && (
        <ul className="queue" aria-label="Queued messages">
          {queue.map((item, i) => (
            <li key={item.id}>
              <span className="queue-text" title={item.text}>
                {item.text || item.files.map((a) => a.file.name).join(', ')}
              </span>
              {!!item.files.length && !!item.text && (
                <span className="faint">
                  <Paperclip size={12} className="icon" aria-hidden="true" /> {item.files.length}
                </span>
              )}
              {i === 0 && held === 'failed' && <span className="queue-failed">Not sent</span>}
              {i === 0 && held === 'stopped' && <span className="faint">Paused</span>}
              <button type="button" className="queue-action" onClick={() => sendNow(item)}>
                <SendHorizontal size={14} className="icon" aria-hidden="true" />
                {busy ? 'Send now' : held === 'failed' ? 'Retry' : 'Send'}
              </button>
              <button type="button" className="composer-icon" aria-label="Remove from queue" onClick={() => discard(item)}>
                <X size={14} className="icon" aria-hidden="true" />
              </button>
            </li>
          ))}
        </ul>
      )}
      {showList && <Suggestions items={items} active={selected} status={status} onHover={setActive} onPick={pick} />}
      <label>
        <span className="sr-only">Message to Claude</span>
        <textarea
          ref={input}
          value={text}
          onChange={(e) => {
            setText(e.target.value)
            setCaret(e.target.selectionStart)
            setActive(0)
            if (!triggerAt(e.target.value, e.target.selectionStart)) setDismissed(null)
          }}
          onSelect={(e) => setCaret(e.currentTarget.selectionStart)}
          onFocus={() => {
            setFocused(true)
            // adianta a lista: perguntar ao Claude Code leva alguns segundos
            loadCatalog(workspaceId)
          }}
          onBlur={() => setFocused(false)}
          aria-autocomplete="list"
          aria-controls={showList ? 'suggestions' : undefined}
          aria-activedescendant={showList && items.length ? optionId(selected) : undefined}
          onKeyDown={onKey}
          onPaste={onPaste}
          placeholder={
            session?.state === 'waiting_for_user'
              ? 'Answer the request above, or press Stop to redirect Claude…'
              : conductor
                ? 'Describe what you need. Type / for commands'
                : 'What do you want to work on? Type / or @'
          }
        />
      </label>
      {argumentHint && <p className="argument-hint">{argumentHint}</p>}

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
          {!conductor && mode !== 'ask' && (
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
          {!conductor && (
            <Popover label="MCP servers" trigger={<Blocks size={18} className="icon" aria-hidden="true" />}>
              {(close) => <McpMenu workspaceId={workspaceId} close={close} />}
            </Popover>
          )}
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
                {!conductor &&
                  (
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
                  // um comando só vale no começo da mensagem
                  disabled={!!text}
                  onClick={() => {
                    setDismissed(null)
                    write('/')
                    close()
                  }}
                >
                  <Slash size={16} className="icon" aria-hidden="true" />
                  <span className="menu-label">Commands and skills</span>
                  <kbd>/</kbd>
                </button>
                {!conductor && (
                  <>
                    <button
                      type="button"
                      className="menu-row"
                      onClick={() => {
                        setDismissed(null)
                        write(`${text}${text && !/\s$/.test(text) ? ' ' : ''}@`)
                        close()
                      }}
                    >
                      <AtSign size={16} className="icon" aria-hidden="true" />
                      <span className="menu-label">Mention file or agent</span>
                      <kbd>@</kbd>
                    </button>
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
                  </>
                )}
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
          {busy && (
            <button
              type="button"
              className="send-btn"
              aria-label="Stop"
              title="Stop"
              onClick={stop}
            >
              <Square size={14} className="icon" fill="currentColor" aria-hidden="true" />
            </button>
          )}
          {(!busy || hasContent) && (
            <button
              type="button"
              className="send-btn"
              aria-label={busy ? 'Add to queue' : 'Send'}
              title={busy ? 'Add to queue' : 'Send'}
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
