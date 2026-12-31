// SPDX-License-Identifier: AGPL-3.0-or-later
// A janela do mascote (`#/pet`): o personagem, o balão e a mini conversa com o conductor.
import { useCallback, useEffect, useReducer, useRef, useState, type Dispatch, type PointerEvent } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { ChevronDown, ExternalLink } from 'lucide-react'
import { desktop } from '../../api/connection'
import { bubbleReducer, currentNotice, noBubbles, type BubbleAction, type Bubbles } from '../../state/bubble'
import { useStore } from '../../state/ctx'
import { message } from '../../state/format'
import { on, pet, type PetLayout, type PetMode } from '../../state/petBridge'
import { StoreProvider } from '../../state/store'
import { useCharacters } from '../../state/useCharacters'
import { useCharacterState } from '../../state/useCharacterState'
import { useTip } from '../../state/useCuriosity'
import { CharacterSprite } from '../CharacterSprite'
import { ChatPane } from '../ChatPane'
import { PetBubble, TipBubble } from './PetBubble'

/** Quanto o ponteiro anda antes de virar arrasto: um clique não move a janela. */
const DRAG_PX = 4

function Character({ expanded, onToggle }: { expanded: boolean; onToggle: () => void }) {
  const { data } = useCharacters()
  const mood = useCharacterState()
  const press = useRef<{ x: number; y: number } | null>(null)
  const dragged = useRef(false)
  const doc = data && data.docs[data.list.find((c) => c.active)?.id ?? '']

  const move = (e: PointerEvent) => {
    const from = press.current
    if (!from || Math.hypot(e.screenX - from.x, e.screenY - from.y) < DRAG_PX) return
    press.current = null
    dragged.current = true
    if (desktop) void getCurrentWindow().startDragging()
  }

  return (
    <button
      type="button"
      className="pet-character"
      aria-expanded={expanded}
      aria-label={`${doc?.name ?? 'Mascot'}, ${mood}. ${expanded ? 'Close' : 'Open'} the chat`}
      onPointerDown={(e) => {
        dragged.current = false
        press.current = e.button === 0 ? { x: e.screenX, y: e.screenY } : null
      }}
      onPointerMove={move}
      onPointerUp={() => (press.current = null)}
      onClick={(e) => {
        // `detail` 0 é o teclado, que não arrasta.
        if (e.detail === 0 || !dragged.current) onToggle()
      }}
      onContextMenu={(e) => {
        e.preventDefault()
        void pet.menu()
      }}
    >
      {doc && <CharacterSprite character={doc} state={mood} scale={4} />}
    </button>
  )
}

function Conversation({ focus, onClose }: { focus: number; onClose: () => void }) {
  const { state, actions } = useStore()
  const { conductor, connection } = state
  const [error, setError] = useState<string | null>(null)
  const root = useRef<HTMLElement>(null)
  const session = conductor ? state.sessions[conductor.sessionId] : undefined
  const open = useCallback(
    () =>
      actions.openConductor().then(
        () => setError(null),
        (e) => setError(message(e)),
      ),
    [actions],
  )
  // Cada vez que abre (e ao reconectar): a conversa pode ter sido recriada.
  useEffect(() => {
    if (connection === 'online') void open()
  }, [connection, focus, open])

  const ready = !!session
  useEffect(() => {
    // Depois de a janela ganhar o foco.
    const timer = window.setTimeout(() => root.current?.querySelector('textarea')?.focus(), 80)
    return () => window.clearTimeout(timer)
  }, [focus, ready])

  const failed = error ?? state.error

  return (
    <section ref={root} className="pet-chat" aria-label="Chat">
      <header className="pet-chat-head">
        <h1>{conductor?.name ?? 'Conductor'}</h1>
        {connection === 'offline' && <span className="faint">Reconnecting…</span>}
        <button
          type="button"
          className="icon-btn"
          aria-label="Open in Aidle"
          title="Open in Aidle"
          onClick={() => actions.go({ name: 'conductor' })}
        >
          <ExternalLink size={14} className="icon" aria-hidden="true" />
        </button>
        <button type="button" className="icon-btn" aria-label="Close chat" title="Close (Esc)" onClick={onClose}>
          <ChevronDown size={16} className="icon" aria-hidden="true" />
        </button>
      </header>
      {failed && (
        <p className="pet-chat-error form-error" role="alert">
          {failed}
        </p>
      )}
      {conductor && session ? (
        <ChatPane workspace={conductor.workspace} session={session} conductor={conductor.name} />
      ) : (
        <p className="pet-chat-wait muted">Opening the conversation…</p>
      )}
    </section>
  )
}

function Pet({ bubbles, notify }: { bubbles: Bubbles; notify: Dispatch<BubbleAction> }) {
  const { state, actions } = useStore()
  const [expanded, setExpanded] = useState(false)
  /** Sobe a cada vez que a conversa deve pegar o foco. */
  const [focus, setFocus] = useState(0)
  const notice = currentNotice(bubbles, expanded)
  const tip = useTip(state.settings.petCuriosities, state.connection === 'online')
  // Um aviso sempre passa na frente da curiosidade.
  const showTip = !notice && !expanded && tip.visible
  const mode: PetMode = expanded ? 'chat' : notice || showTip ? 'bubble' : 'sprite'
  /** O que está desenhado: muda só depois de a janela mudar de tamanho. */
  const [shown, setShown] = useState<{ mode: PetMode; layout: PetLayout }>({
    mode: 'sprite',
    layout: { right: true, bottom: true },
  })
  const [opened, setOpened] = useState(false)
  const isOpen = useRef(false)
  useEffect(() => {
    isOpen.current = expanded
  }, [expanded])

  const expand = useCallback(() => {
    setExpanded(true)
    setOpened(true)
    setFocus((n) => n + 1)
  }, [])
  const toggle = () => (expanded ? setExpanded(false) : expand())

  useEffect(() => {
    let stale = false
    pet.layout(mode).then(
      (layout) => !stale && setShown({ mode, layout }),
      (e) => console.warn('falha ao redimensionar o mascote', e),
    )
    return () => {
      stale = true
    }
  }, [mode])

  // O atalho global: fecha se a conversa está aberta e em foco; senão abre ou traz para a frente.
  useEffect(() => {
    const stop = on('pet:toggle-chat', () => {
      if (isOpen.current && document.hasFocus()) return setExpanded(false)
      // Depois de um arrasto, a janela pode passar a crescer para outro lado.
      if (isOpen.current) void pet.layout('chat').then((layout) => setShown({ mode: 'chat', layout }))
      expand()
    })
    // Só depois de escutar: o que pediram antes vem na resposta.
    void pet.ready().then((ready) => ready.openChat && expand())
    return stop
  }, [expand])

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // Um menu aberto fecha primeiro.
      if (e.key !== 'Escape' || e.defaultPrevented || document.querySelector('.popover-panel')) return
      setExpanded(false)
    }
    // Só a janela principal tem o que é preciso para abrir um link.
    const onLink = (e: MouseEvent) => {
      if (!desktop || !(e.target as Element).closest?.('a[href]')) return
      e.preventDefault()
      e.stopPropagation()
      actions.go({ name: 'conductor' })
    }
    window.addEventListener('keydown', onKey)
    document.addEventListener('click', onLink, true)
    return () => {
      window.removeEventListener('keydown', onKey)
      document.removeEventListener('click', onLink, true)
    }
  }, [actions])

  const { sessions, workspaces, events } = state
  useEffect(
    () => notify({ type: 'prune', data: { sessions, workspaces, events } }),
    [sessions, workspaces, events, bubbles.attention, notify],
  )
  const until = bubbles.done?.until
  useEffect(() => {
    if (!until) return
    const timer = window.setTimeout(() => notify({ type: 'expire', now: Date.now() }), until - Date.now())
    return () => window.clearTimeout(timer)
  }, [until, notify])

  const open = () => {
    if (!notice) return
    const { alert, count } = notice
    if (alert.kind === 'done') notify({ type: 'dismiss', alert })
    if (alert.conductor) return expand()
    if (count > 1) return actions.go({ name: 'overview' })
    actions.go({ name: 'workspace', id: alert.workspaceId })
    if (alert.sessionId) actions.selectSession(alert.workspaceId, alert.sessionId)
  }

  return (
    <div
      className="pet"
      data-mode={shown.mode}
      data-right={shown.layout.right}
      data-bottom={shown.layout.bottom}
      data-browser={!desktop}
    >
      {/* Depois de aberta, só se esconde: o rascunho, a fila e a rolagem continuam. */}
      {opened && <Conversation focus={focus} onClose={() => setExpanded(false)} />}
      {showTip && tip.item && shown.mode !== 'sprite' && (
        <TipBubble
          item={tip.item}
          more={tip.more}
          leaving={tip.leaving}
          onNext={tip.next}
          onDismiss={tip.hide}
        />
      )}
      {notice && shown.mode !== 'sprite' && (
        <PetBubble notice={notice} onOpen={open} onDismiss={() => notify({ type: 'dismiss', alert: notice.alert })} />
      )}
      <Character expanded={expanded} onToggle={toggle} />
    </div>
  )
}

export function PetApp() {
  const [bubbles, notify] = useReducer(bubbleReducer, noBubbles)
  return (
    <StoreProvider surface="pet" onAlert={(alert) => notify({ type: 'push', alert, now: Date.now() })}>
      <Pet bubbles={bubbles} notify={notify} />
    </StoreProvider>
  )
}
