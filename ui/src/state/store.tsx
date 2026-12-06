// Estado do protótipo + simulação do agente. Nada aqui fala com o daemon: quando o
// backend existir, `actions` vira o cliente da API e este reducer vira cache de eventos.
import {
  useCallback,
  useEffect,
  useMemo,
  useReducer,
  useRef,
  type ReactNode,
} from 'react'
import { Ctx } from './ctx'
import { NEW_SESSION } from './format'
import { loadSettings, saveSettings, type Settings } from './settings'
import { diffs, initialSessions, initialWorkspaces, hhmm, NOW, repoChecks } from '../mock/data'
import type {
  ChatEvent,
  DiffComment,
  PermissionMode,
  Session,
  Theme,
  Workspace,
  WorkspaceStatus,
} from '../types'

export type Route = { name: 'overview' } | { name: 'workspace'; id: string } | { name: 'settings'; section: string }
export type Pane = 'chat' | 'changes' | 'terminal'

export type State = {
  theme: Theme
  route: Route
  /** Para onde o botão Back das configurações volta. */
  backTo: Route
  settings: Settings
  workspaces: Workspace[]
  sessions: Record<string, Session>
  activeSession: Record<string, string>
  /** Workspaces em que a aba do PR (e não uma sessão) está aberta. */
  prView: Record<string, boolean>
  comments: DiffComment[]
  dialogOpen: boolean
  sidebarOpen: boolean
  pane: Pane
}

type Action =
  | { type: 'theme'; theme: Theme }
  | { type: 'route'; route: Route }
  | { type: 'settings'; patch: Partial<Settings> }
  | { type: 'dialog'; open: boolean }
  | { type: 'sidebar'; open: boolean }
  | { type: 'pane'; pane: Pane }
  | { type: 'active-session'; workspaceId: string; sessionId: string }
  | { type: 'pr-view'; workspaceId: string; open: boolean }
  | { type: 'add-workspace'; workspace: Workspace }
  | { type: 'patch-workspace'; id: string; patch: Partial<Workspace> }
  | { type: 'add-session'; session: Session }
  | { type: 'patch-session'; id: string; patch: Partial<Session> }
  | { type: 'add-event'; sessionId: string; event: ChatEvent }
  | { type: 'patch-event'; sessionId: string; eventId: string; patch: Partial<ChatEvent> }
  | { type: 'append-text'; sessionId: string; eventId: string; chunk: string }
  | { type: 'add-cost'; sessionId: string; usd: number }
  | { type: 'comment-add'; comment: DiffComment }
  | { type: 'comment-remove'; id: string }
  | { type: 'comments-sent'; workspaceId: string }

function readTheme(): Theme {
  const q = new URLSearchParams(window.location.search).get('theme')
  if (q === 'light' || q === 'dark') return q
  try {
    const saved = localStorage.getItem('aidle-theme')
    if (saved === 'light' || saved === 'dark') return saved
  } catch {
    /* sem storage: segue o padrão */
  }
  return 'dark'
}

/** `#/workspace/lisbon` abre o workspace; qualquer outra coisa abre o Overview. */
function readRoute(): Route {
  const sec = /^#\/settings\/([\w:-]+)$/.exec(window.location.hash)
  if (sec) return { name: 'settings', section: sec[1] }
  const m = /^#\/workspace\/([\w-]+)$/.exec(window.location.hash)
  return m && initialWorkspaces.some((w) => w.id === m[1]) ? { name: 'workspace', id: m[1] } : { name: 'overview' }
}

const init = (): State => ({
  theme: readTheme(),
  route: readRoute(),
  backTo: { name: 'overview' },
  settings: loadSettings(),
  workspaces: initialWorkspaces,
  sessions: Object.fromEntries(initialSessions.map((s) => [s.id, s])),
  activeSession: Object.fromEntries(
    initialWorkspaces.filter((w) => w.sessionIds.length).map((w) => [w.id, w.sessionIds[0]]),
  ),
  prView: {},
  comments: [],
  dialogOpen: false,
  sidebarOpen: false,
  pane: 'chat',
})

function mapSession(state: State, id: string, fn: (s: Session) => Session): State {
  const s = state.sessions[id]
  return s ? { ...state, sessions: { ...state.sessions, [id]: fn(s) } } : state
}

function reducer(state: State, a: Action): State {
  switch (a.type) {
    case 'theme':
      return { ...state, theme: a.theme }
    case 'route':
      return {
        ...state,
        route: a.route,
        backTo: a.route.name === 'settings' && state.route.name !== 'settings' ? state.route : state.backTo,
        sidebarOpen: false,
        pane: 'chat',
      }
    case 'settings':
      return { ...state, settings: { ...state.settings, ...a.patch } }
    case 'dialog':
      return { ...state, dialogOpen: a.open }
    case 'sidebar':
      return { ...state, sidebarOpen: a.open }
    case 'pane':
      return { ...state, pane: a.pane }
    case 'active-session':
      return {
        ...state,
        activeSession: { ...state.activeSession, [a.workspaceId]: a.sessionId },
        prView: { ...state.prView, [a.workspaceId]: false },
      }
    case 'pr-view':
      return { ...state, prView: { ...state.prView, [a.workspaceId]: a.open } }
    case 'add-workspace':
      return { ...state, workspaces: [...state.workspaces, a.workspace] }
    case 'patch-workspace':
      return {
        ...state,
        workspaces: state.workspaces.map((w) => (w.id === a.id ? { ...w, ...a.patch } : w)),
      }
    case 'add-session':
      return {
        ...state,
        sessions: { ...state.sessions, [a.session.id]: a.session },
        workspaces: state.workspaces.map((w) =>
          w.id === a.session.workspaceId ? { ...w, sessionIds: [...w.sessionIds, a.session.id] } : w,
        ),
        activeSession: { ...state.activeSession, [a.session.workspaceId]: a.session.id },
        prView: { ...state.prView, [a.session.workspaceId]: false },
      }
    case 'patch-session':
      return mapSession(state, a.id, (s) => ({ ...s, ...a.patch }))
    case 'add-event':
      return mapSession(state, a.sessionId, (s) => ({ ...s, events: [...s.events, a.event] }))
    case 'patch-event':
      return mapSession(state, a.sessionId, (s) => ({
        ...s,
        events: s.events.map((e) => (e.id === a.eventId ? ({ ...e, ...a.patch } as ChatEvent) : e)),
      }))
    case 'append-text':
      return mapSession(state, a.sessionId, (s) => ({
        ...s,
        events: s.events.map((e) =>
          e.id === a.eventId && e.kind === 'assistant' ? { ...e, text: e.text + a.chunk } : e,
        ),
      }))
    case 'add-cost':
      return mapSession(state, a.sessionId, (s) => ({
        ...s,
        costUsd: Math.round((s.costUsd + a.usd) * 100) / 100,
      }))
    case 'comment-add':
      return { ...state, comments: [...state.comments, a.comment] }
    case 'comment-remove':
      return { ...state, comments: state.comments.filter((c) => c.id !== a.id) }
    case 'comments-sent':
      return {
        ...state,
        comments: state.comments.map((c) => (c.workspaceId === a.workspaceId ? { ...c, sent: true } : c)),
      }
  }
}

export type Actions = {
  setTheme: (t: Theme) => void
  go: (r: Route) => void
  goBack: () => void
  setSettings: (patch: Partial<Settings>) => void
  openDialog: (open: boolean) => void
  openSidebar: (open: boolean) => void
  setPane: (p: Pane) => void
  selectSession: (workspaceId: string, sessionId: string) => void
  newSession: (workspaceId: string) => void
  showPr: (workspaceId: string) => void
  mergePr: (workspaceId: string) => void
  send: (workspaceId: string, sessionId: string | undefined, text: string) => void
  stop: (sessionId: string) => void
  respond: (sessionId: string, eventId: string, decision: 'allow' | 'always' | 'deny') => void
  setMode: (sessionId: string, mode: PermissionMode) => void
  setModel: (sessionId: string, model: string) => void
  setStatus: (workspaceId: string, status: WorkspaceStatus) => void
  createPr: (workspaceId: string) => void
  createWorkspace: (repoId: string, name: string, base: string) => void
  retrySetup: (workspaceId: string) => void
  addComment: (c: Omit<DiffComment, 'id' | 'sent'>) => void
  removeComment: (id: string) => void
  sendComments: (workspaceId: string) => void
}

let uid = 0
const nextId = (p: string) => `${p}-${++uid}`

export function StoreProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(reducer, undefined, init)
  const stateRef = useRef(state)
  useEffect(() => {
    stateRef.current = state
  })

  // Cada sessão e cada criação de workspace guarda seus timers para poder parar.
  const timers = useRef(new Map<string, number[]>())
  const later = useCallback((key: string, ms: number, fn: () => void) => {
    const id = window.setTimeout(fn, ms)
    timers.current.set(key, [...(timers.current.get(key) ?? []), id])
  }, [])
  const clear = useCallback((key: string) => {
    timers.current.get(key)?.forEach((t) => window.clearTimeout(t))
    timers.current.delete(key)
  }, [])
  useEffect(() => {
    const map = timers.current
    return () => map.forEach((ids) => ids.forEach((t) => window.clearTimeout(t)))
  }, [])

  useEffect(() => {
    const r = state.route
    const hash = r.name === 'workspace' ? `#/workspace/${r.id}` : r.name === 'settings' ? `#/settings/${r.section}` : '#/'
    if (window.location.hash !== hash) window.history.replaceState(null, '', hash)
  }, [state.route])

  useEffect(() => {
    saveSettings(state.settings)
    document.documentElement.dataset.motion = state.settings.reduceMotion ? 'reduced' : 'full'
  }, [state.settings])

  useEffect(() => {
    document.documentElement.dataset.theme = state.theme
    try {
      localStorage.setItem('aidle-theme', state.theme)
    } catch {
      /* ignora */
    }
  }, [state.theme])

  const clock = () => hhmm(NOW)

  /** Escreve um texto como se chegasse por `text_delta`, palavra a palavra. */
  const streamAssistant = useCallback(
    (sessionId: string, text: string, startDelay: number, onDone: () => void) => {
      const eventId = nextId('ev')
      later(sessionId, startDelay, () => {
        dispatch({
          type: 'add-event',
          sessionId,
          event: { id: eventId, kind: 'assistant', at: clock(), text: '', streaming: true },
        })
        const words = text.split(/(\s+)/)
        let t = 0
        words.forEach((w) => {
          t += 22
          later(sessionId, t, () => dispatch({ type: 'append-text', sessionId, eventId, chunk: w }))
        })
        later(sessionId, t + 30, () => {
          dispatch({ type: 'patch-event', sessionId, eventId, patch: { streaming: false } })
          onDone()
        })
      })
    },
    [later],
  )

  const finish = useCallback(
    (sessionId: string, usd: number) => {
      dispatch({ type: 'add-cost', sessionId, usd })
      dispatch({ type: 'patch-session', id: sessionId, patch: { state: 'idle' } })
    },
    [],
  )

  const actions = useMemo<Actions>(
    () => ({
      setTheme: (theme) => dispatch({ type: 'theme', theme }),
      go: (route) => dispatch({ type: 'route', route }),
      goBack: () => dispatch({ type: 'route', route: stateRef.current.backTo }),
      setSettings: (patch) => dispatch({ type: 'settings', patch }),
      openDialog: (open) => dispatch({ type: 'dialog', open }),
      openSidebar: (open) => dispatch({ type: 'sidebar', open }),
      setPane: (pane) => dispatch({ type: 'pane', pane }),
      selectSession: (workspaceId, sessionId) =>
        dispatch({ type: 'active-session', workspaceId, sessionId }),

      newSession: (workspaceId) =>
        dispatch({
          type: 'add-session',
          session: {
            id: nextId('session'),
            workspaceId,
            title: NEW_SESSION,
            state: 'idle',
            model: stateRef.current.settings.defaultModel,
            permissionMode: stateRef.current.settings.defaultMode,
            costUsd: 0,
            events: [],
          },
        }),

      send: (workspaceId, sessionId, text) => {
        let sid = sessionId
        if (!sid) {
          // Primeiro uso de um workspace sem sessão: cria a sessão na hora.
          sid = nextId('session')
          dispatch({
            type: 'add-session',
            session: {
              id: sid,
              workspaceId,
              title: text.slice(0, 32),
              state: 'idle',
              model: stateRef.current.settings.defaultModel,
              permissionMode: stateRef.current.settings.defaultMode,
              costUsd: 0,
              events: [],
            },
          })
        }
        const id = sid
        const current = stateRef.current.sessions[id]
        if (current && current.title === NEW_SESSION && current.events.length === 0)
          dispatch({ type: 'patch-session', id, patch: { title: text.slice(0, 32) } })
        dispatch({
          type: 'add-event',
          sessionId: id,
          event: { id: nextId('ev'), kind: 'user', at: clock(), text },
        })
        dispatch({ type: 'patch-session', id, patch: { state: 'running' } })
        const mode = stateRef.current.sessions[id]?.permissionMode
        const reply =
          mode === 'plan'
            ? "Here's the plan, with nothing changed yet. First I read the files this touches. Then I make the smallest edit that works and run the tests. Tell me if you want a different order."
            : "On it. I'll read the files this touches first, then make the change and run the tests. I'll ask before running anything outside the workspace."
        streamAssistant(id, reply, 700, () => finish(id, 0.04))
      },

      stop: (sessionId) => {
        clear(sessionId)
        const s = stateRef.current.sessions[sessionId]
        s?.events.forEach((e) => {
          if (e.kind === 'assistant' && e.streaming)
            dispatch({ type: 'patch-event', sessionId, eventId: e.id, patch: { streaming: false } })
          if (e.kind === 'tool' && e.status === 'running')
            dispatch({ type: 'patch-event', sessionId, eventId: e.id, patch: { status: 'error', output: 'Stopped' } })
        })
        dispatch({ type: 'patch-session', id: sessionId, patch: { state: 'idle' } })
      },

      respond: (sessionId, eventId, decision) => {
        const session = stateRef.current.sessions[sessionId]
        const ev = session?.events.find((e) => e.id === eventId)
        if (!session || !ev || ev.kind !== 'permission') return
        if (decision === 'deny') {
          dispatch({ type: 'patch-event', sessionId, eventId, patch: { status: 'denied' } })
          dispatch({ type: 'patch-session', id: sessionId, patch: { state: 'running' } })
          streamAssistant(
            sessionId,
            "Understood, I won't run that. I can explain what it would have checked, or wait until you're ready for me to try again.",
            600,
            () => finish(sessionId, 0.03),
          )
          return
        }
        dispatch({
          type: 'patch-event',
          sessionId,
          eventId,
          patch: { status: 'allowed', always: decision === 'always' },
        })
        dispatch({ type: 'patch-session', id: sessionId, patch: { state: 'running' } })
        const toolId = nextId('ev')
        const isClippy = ev.command.includes('clippy')
        later(sessionId, 400, () =>
          dispatch({
            type: 'add-event',
            sessionId,
            event: { id: toolId, kind: 'tool', at: clock(), name: ev.tool, summary: ev.command, status: 'running' },
          }),
        )
        later(sessionId, 1900, () =>
          dispatch({
            type: 'patch-event',
            sessionId,
            eventId: toolId,
            patch: {
              status: 'done',
              output: isClippy
                ? 'Finished `dev` profile in 21.8s, 0 warnings'
                : 'test cria_e_remove_worktree ... ok\ntest result: ok. 1 passed; 0 failed',
            },
          }),
        )
        streamAssistant(
          sessionId,
          isClippy
            ? 'Clippy is clean on every target with warnings denied. The Windows leg is ready to run in CI once this branch is pushed.'
            : 'Both paths work: the worktree is created with its own branch and removed even with local changes. The test passes. Next I would serialize git calls per repository.',
          2100,
          () => finish(sessionId, 0.06),
        )
      },

      setMode: (id, permissionMode) => dispatch({ type: 'patch-session', id, patch: { permissionMode } }),
      setModel: (id, model) => dispatch({ type: 'patch-session', id, patch: { model } }),
      setStatus: (id, status) => dispatch({ type: 'patch-workspace', id, patch: { status } }),
      showPr: (workspaceId) => dispatch({ type: 'pr-view', workspaceId, open: true }),

      createPr: (id) => {
        const w = stateRef.current.workspaces.find((x) => x.id === id)
        if (!w) return
        const sid = stateRef.current.activeSession[id] ?? w.sessionIds[0]
        const title = stateRef.current.sessions[sid]?.title ?? w.branch
        const files = diffs[id] ?? []
        const names = repoChecks[w.repoId] ?? ['Test', 'Build']
        const sha = Math.random().toString(16).slice(2, 9)
        dispatch({
          type: 'patch-workspace',
          id,
          patch: {
            status: 'review',
            pr: {
              number: 51,
              state: 'open',
              title,
              description: `## What\n${files.map((f) => `- ${f.status === 'A' ? 'Add' : 'Update'} \`${f.path}\``).join('\n')}`,
              reviewers: [],
              runs: names.map((name) => ({ name, state: 'pending' as const })),
              commits: [{ sha, message: title, ago: 'just now' }],
            },
          },
        })
        dispatch({ type: 'pr-view', workspaceId: id, open: true })
        // O CI do protótipo termina um check de cada vez.
        names.forEach((_, i) =>
          later(`pr-${id}`, 1400 * (i + 1), () => {
            const pr = stateRef.current.workspaces.find((x) => x.id === id)?.pr
            if (!pr) return
            dispatch({
              type: 'patch-workspace',
              id,
              patch: { pr: { ...pr, runs: pr.runs.map((r, j) => (j === i ? { ...r, state: 'passing' as const } : r)) } },
            })
          }),
        )
      },

      mergePr: (id) => {
        const pr = stateRef.current.workspaces.find((x) => x.id === id)?.pr
        if (!pr || pr.state === 'merged') return
        dispatch({ type: 'patch-workspace', id, patch: { pr: { ...pr, state: 'merged' }, status: 'done' } })
      },

      createWorkspace: (repoId, name, base) => {
        const id = name.toLowerCase().replace(/[^a-z0-9-]+/g, '-') || 'workspace'
        const steps = ['Create worktree', 'Copy .env files', 'Run setup script']
        dispatch({
          type: 'add-workspace',
          workspace: {
            id,
            name: id,
            repoId,
            branch: `${stateRef.current.settings.branchPrefix}${id}`,
            base,
            status: 'in_progress',
            life: 'creating',
            setup: { steps, done: 0 },
            sessionIds: [],
          },
        })
        dispatch({ type: 'dialog', open: false })
        dispatch({ type: 'route', route: { name: 'workspace', id } })
        steps.forEach((_, i) =>
          later(`ws-${id}`, 900 * (i + 1), () => {
            if (i === steps.length - 1) {
              dispatch({ type: 'patch-workspace', id, patch: { life: 'ready', setup: undefined } })
            } else {
              dispatch({ type: 'patch-workspace', id, patch: { setup: { steps, done: i + 1 } } })
            }
          }),
        )
      },

      retrySetup: (id) => {
        const w = stateRef.current.workspaces.find((x) => x.id === id)
        if (!w?.setup) return
        const steps = w.setup.steps
        dispatch({ type: 'patch-workspace', id, patch: { life: 'creating', setup: { steps, done: 2 } } })
        later(`ws-${id}`, 1400, () =>
          dispatch({ type: 'patch-workspace', id, patch: { life: 'ready', setup: undefined } }),
        )
      },

      addComment: (c) =>
        dispatch({ type: 'comment-add', comment: { ...c, id: nextId('c'), sent: false } }),
      removeComment: (id) => dispatch({ type: 'comment-remove', id }),
      sendComments: (workspaceId) => {
        const pending = stateRef.current.comments.filter((c) => c.workspaceId === workspaceId && !c.sent)
        if (!pending.length) return
        const text =
          'Review comments on the diff:\n' +
          pending.map((c) => `${c.path.split('/').pop()}:${c.line} — ${c.body}`).join('\n')
        dispatch({ type: 'comments-sent', workspaceId })
        const w = stateRef.current.workspaces.find((x) => x.id === workspaceId)
        const sid = stateRef.current.activeSession[workspaceId] ?? w?.sessionIds[0]
        actionsRef.current?.send(workspaceId, sid, text)
      },
    }),
    [clear, finish, later, streamAssistant],
  )
  const actionsRef = useRef<Actions | null>(null)
  useEffect(() => {
    actionsRef.current = actions
  }, [actions])

  return <Ctx.Provider value={{ state, actions }}>{children}</Ctx.Provider>
}

