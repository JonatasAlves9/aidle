// SPDX-License-Identifier: AGPL-3.0-or-later
// Estado da UI. Os dados vêm do daemon (REST + WebSocket); aqui ficam só o espelho deles e
// o que é da tela (rota, diálogos, preferências).
import { useEffect, useMemo, useReducer, useRef, type ReactNode } from 'react'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { api, pulls } from '../api/client'
import { desktop } from '../api/connection'
import { travel, visit } from './nav'
import type { CreateWorkspaceBody } from '../api/generated/CreateWorkspaceBody'
import type { PermissionBody } from '../api/generated/PermissionBody'
import type { PullRequestStatusDto } from '../api/generated/PullRequestStatusDto'
import type { RepositoryPatchBody } from '../api/generated/RepositoryPatchBody'
import type { RoutineDto } from '../api/generated/RoutineDto'
import type { SessionPatchBody } from '../api/generated/SessionPatchBody'
import type { DiffComment, PermissionMode, Theme, Workspace, WorkspaceStatus } from '../types'
import { alertFor, allowed, raise, unlockAlerts, type Alert } from './alerts'
import { announcePrefs, isRoute, on, pet, PREFS, type Navigation } from './petBridge'
import { markUnread } from './unread'
import { withAttachments } from './attachments'
import { Ctx } from './ctx'
import { message, titleFrom } from './format'
import {
  addEvents,
  applyMessage,
  emptyData,
  fromSnapshot,
  removeSession,
  upsertSession,
  upsertWorkspace,
  type ServerData,
} from './server'
import { sessionsOf } from './derive'
import { prRequest, type PrAsk } from './prRequest'
import { applyAppearance } from './appearance'
import { loadSettings, saveSettings, type Settings } from './settings'
import { startSync } from './sync'

export type Route =
  | { name: 'overview' }
  | { name: 'routines' }
  | { name: 'conductor' }
  | { name: 'workspace'; id: string }
  | { name: 'settings'; section: string }
  /** Sem `id`, a lista. `celebrate` só vale logo depois de finalizar: não vai para o endereço. */
  | { name: 'finished'; id?: string; celebrate?: boolean }
export type Dialog =
  | { type: 'search' }
  | { type: 'add-mcp'; workspaceId: string }
  | { type: 'workspace' }
  | { type: 'repository' }
  /** Sem `routine`, uma nova. */
  | { type: 'routine'; routine?: RoutineDto }
  | { type: 'archive'; workspaceId: string }
  | { type: 'delete-session'; sessionId: string; messages: number }
  | { type: 'merge-pr'; workspaceId: string; number: number; headOid: string }
/** Valor de `files[...].active` quando a aba aberta é a do pull request. */
export const PR_TAB = ':pr'

/** `preview`: a aba provisória, que o próximo arquivo aberto substitui. */
export type FileTabs = { open: string[]; active: string | null; preview?: string | null }

const noTabs: FileTabs = { open: [], active: null }

export type Handoff = { files: File[]; text?: string }

export type Draft = { model: string; effort: string; permissionMode: PermissionMode }

/** O conductor, como o daemon o descreveu. O workspace dele não entra na lista dos outros. */
export type Conductor = { name: string; workspace: Workspace; sessionId: string }

export type State = ServerData & {
  /** `null` até o daemon responder. */
  conductor: Conductor | null
  theme: Theme
  route: Route
  /** Para onde o botão Back das configurações volta. */
  /** Histórico de telas, para voltar e avançar. */
  past: Route[]
  future: Route[]
  /** Sidebar e painel direito abertos. */
  panels: Panels
  backTo: Route
  settings: Settings
  /** `loading` até o primeiro snapshot. */
  connection: 'loading' | 'online' | 'offline'
  loaded: boolean
  /** Sessões com o histórico completo. */
  history: Record<string, boolean>
  activeSession: Record<string, string>
  /** Arquivos abertos em abas, por workspace. `active` nulo mostra o chat. */
  files: Record<string, FileTabs>
  dialog: Dialog | null
  /** O que o daemon disse por último sobre o PR de cada workspace. */
  pulls: Record<string, PullRequestStatusDto>
  /** Em telas estreitas, qual metade do workspace aparece. */
  pane: 'chat' | 'review'
  comments: DiffComment[]
  /** Anexos (e um começo de texto) que o campo de mensagem de um workspace deve receber. */
  handoff: Record<string, Handoff>
  sidebarOpen: boolean
  /** Último erro de uma ação, mostrado no rodapé. */
  error: string | null
  /** O mascote está na tela (só a janela principal acompanha). */
  petVisible: boolean
  /** Por que o atalho global não pôde ser registrado. */
  shortcutError: string | null
}

type Action =
  | { type: 'set'; patch: Partial<State> }
  | { type: 'route'; route: Route }
  | { type: 'travel'; delta: -1 | 1 }
  | { type: 'panel'; side: keyof Panels }
  | { type: 'data'; update: (data: ServerData) => ServerData }
  | { type: 'history'; sessionId: string }
  /** O shell mostrou ou escondeu o mascote (menu, bandeja ou atalho). */
  | { type: 'pet'; visible: boolean }
  | { type: 'pull'; workspaceId: string; status: PullRequestStatusDto }
  | { type: 'select'; workspaceId: string; sessionId: string }

function reducer(state: State, a: Action): State {
  switch (a.type) {
    case 'set':
      return { ...state, ...a.patch }
    case 'route':
      return {
        ...state,
        ...visit(state, a.route),
        backTo: a.route.name === 'settings' && state.route.name !== 'settings' ? state.route : state.backTo,
        sidebarOpen: false,
        pane: 'chat',
      }
    case 'travel': {
      const trail = travel(state, a.delta, new Set(state.workspaces.map((w) => w.id)))
      return trail === state ? state : { ...state, ...trail, sidebarOpen: false, pane: 'chat' }
    }
    case 'panel':
      return { ...state, panels: { ...state.panels, [a.side]: !state.panels[a.side] } }
    case 'pet':
      return {
        ...state,
        petVisible: a.visible,
        settings: state.settings.petShow === a.visible ? state.settings : { ...state.settings, petShow: a.visible },
      }
    case 'data':
      return { ...state, ...a.update(state) }
    case 'pull':
      return { ...state, pulls: { ...state.pulls, [a.workspaceId]: a.status } }
    case 'history':
      return { ...state, history: { ...state.history, [a.sessionId]: true } }
    case 'select':
      return {
        ...state,
        activeSession: { ...state.activeSession, [a.workspaceId]: a.sessionId },
        files: { ...state.files, [a.workspaceId]: { ...(state.files[a.workspaceId] ?? noTabs), active: null } },
      }
  }
}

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

export type Panels = { left: boolean; right: boolean }

function readPanels(): Panels {
  try {
    const saved = JSON.parse(localStorage.getItem('aidle-panels') ?? '{}') as Partial<Panels>
    return { left: saved.left !== false, right: saved.right !== false }
  } catch {
    return { left: true, right: true }
  }
}

function readRoute(): Route {
  const sec = /^#\/settings\/([\w:-]+)$/.exec(window.location.hash)
  if (sec) return { name: 'settings', section: sec[1] }
  if (window.location.hash === '#/routines') return { name: 'routines' }
  if (window.location.hash === '#/conductor') return { name: 'conductor' }
  const m = /^#\/workspace\/([\w-]+)$/.exec(window.location.hash)
  if (m) return { name: 'workspace', id: m[1] }
  const done = /^#\/finished(?:\/([\w-]+))?$/.exec(window.location.hash)
  return done ? { name: 'finished', id: done[1] } : { name: 'overview' }
}

const init = (): State => ({
  ...emptyData,
  conductor: null,
  theme: readTheme(),
  route: readRoute(),
  past: [],
  future: [],
  panels: readPanels(),
  backTo: { name: 'overview' },
  settings: loadSettings(),
  connection: 'loading',
  loaded: false,
  history: {},
  activeSession: {},
  files: {},
  dialog: null,
  pulls: {},
  pane: 'chat',
  comments: [],
  handoff: {},
  sidebarOpen: false,
  error: null,
  petVisible: false,
  shortcutError: null,
})

export type Actions = {
  /** Pede o conductor ao daemon (que cria o que faltar). Rejeita em caso de erro. */
  openConductor: () => Promise<void>
  setTheme: (t: Theme) => void
  go: (r: Route) => void
  /** Tela anterior (-1) ou seguinte (1). */
  travel: (delta: -1 | 1) => void
  togglePanel: (side: keyof Panels) => void
  goBack: () => void
  setSettings: (patch: Partial<Settings>) => void
  openDialog: (dialog: Dialog | null) => void
  openSidebar: (open: boolean) => void
  dismissError: () => void
  selectSession: (workspaceId: string, sessionId: string) => void
  setPane: (pane: State['pane']) => void
  /** Abre o arquivo numa aba (ou volta para a que já existe). `keep` fixa a aba. */
  openFile: (workspaceId: string, path: string, keep?: boolean) => void
  openInEditor: (workspaceId: string, editor: string) => void
  closeFile: (workspaceId: string, path: string) => void
  /** Abre a aba do pull request. */
  showPr: (workspaceId: string) => void
  setPull: (workspaceId: string, status: PullRequestStatusDto) => void
  /** Consulta o daemon (e o GitHub). Silenciosa: uma falha não vira aviso. */
  refreshPull: (workspaceId: string) => void
  /** Volta da aba de arquivo para a conversa. */
  showChat: (workspaceId: string) => void
  addComment: (comment: Omit<DiffComment, 'id'>) => void
  removeComment: (id: string) => void
  loadHistory: (sessionId: string) => void
  newSession: (workspaceId: string) => void
  /** Exclui na hora uma sessão vazia; com conversa, pede confirmação. */
  askDeleteSession: (sessionId: string) => void
  /** Sem `sessionId`, cria a sessão com o rascunho. Devolve `false` se não enviou. */
  send: (
    workspaceId: string,
    sessionId: string | undefined,
    text: string,
    draft?: Draft,
    files?: File[],
  ) => Promise<boolean>
  stop: (sessionId: string) => void
  respond: (sessionId: string, requestId: string, body: PermissionBody) => Promise<void>
  setMode: (sessionId: string, mode: PermissionMode) => void
  setModel: (sessionId: string, model: string) => void
  setEffort: (sessionId: string, effort: string) => void
  setStatus: (workspaceId: string, status: WorkspaceStatus) => void
  /** Depois do merge: branch nova no mesmo worktree, com um aviso anexado para o agente. */
  continueWorkspace: (workspaceId: string) => Promise<void>
  /** Pede ao agente que crie o PR ou envie as mudanças, na sessão aberta. */
  askPr: (workspaceId: string, ask: PrAsk) => Promise<void>
  /** Deixa o pedido de PR no campo de mensagem, para o usuário completar antes de enviar. */
  draftPr: (workspaceId: string) => void
  /** O campo de mensagem já pegou os anexos que o esperavam. */
  takeHandoff: (workspaceId: string) => void
  retrySetup: (workspaceId: string) => void
  setSection: (workspaceId: string, sectionId: string | null) => void
  /** Cria a seção; com um workspace, já o move para ela. */
  addSection: (workspaceId: string | null, name: string) => Promise<void>
  renameSection: (sectionId: string, name: string) => Promise<void>
  deleteSection: (sectionId: string) => void
  // As próximas rejeitam em caso de erro: o formulário que chamou mostra a mensagem.
  createWorkspace: (body: CreateWorkspaceBody) => Promise<void>
  archiveWorkspace: (workspaceId: string, force: boolean, complete?: boolean) => Promise<void>
  deleteSession: (sessionId: string) => Promise<void>
  addRepository: (path: string) => Promise<void>
  updateRepository: (id: string, patch: RepositoryPatchBody) => Promise<void>
  removeRepository: (id: string) => Promise<void>
}

/**
 * `pet` é a janela do mascote: os mesmos dados, mas sem som, sem notificação e sem mexer no
 * endereço; o que leva a outra tela é pedido à janela principal.
 */
export function StoreProvider({
  children,
  surface = 'main',
  onAlert,
}: {
  children: ReactNode
  surface?: 'main' | 'pet'
  /** Os avisos que o modo escolhido deixa passar, para o balão. */
  onAlert?: (alert: Alert) => void
}) {
  const main = surface === 'main'
  const [state, dispatch] = useReducer(reducer, undefined, init)
  const alerted = useRef(onAlert)
  useEffect(() => {
    alerted.current = onAlert
  })
  const stateRef = useRef(state)
  useEffect(() => {
    stateRef.current = state
  })

  const opened = useRef(new Set<string>())

  useEffect(
    () =>
      startSync({
        openSessions: () => [...opened.current],
        onOnline: (online) =>
          dispatch({
            type: 'set',
            patch: online ? { connection: 'online', loaded: true } : { connection: 'offline' },
          }),
        onSnapshot: (snapshot, histories) => {
          dispatch({
            type: 'data',
            update: (d) =>
              histories.reduce((acc, [id, events]) => addEvents(acc, id, events), fromSnapshot(d, snapshot)),
          })
          histories.forEach(([sessionId]) => dispatch({ type: 'history', sessionId }))
        },
        onMessage: (m) => {
          const { settings, route, petVisible } = stateRef.current
          const alert = alertFor(stateRef.current, m)
          if (alert && main) {
            const onScreen = alert.conductor
              ? route.name === 'conductor'
              : route.name === 'workspace' && route.id === alert.workspaceId
            const watching = document.hasFocus() && onScreen
            raise(alert, settings, { watching, bubble: petVisible })
            // Terminou e o usuário não estava olhando: fica um ponto na sidebar até ele abrir.
            if (alert.kind === 'done' && !watching) markUnread(alert.workspaceId)
          } else if (alert && allowed(alert, settings.notificationMode)) alerted.current?.(alert)
          dispatch({ type: 'data', update: (d) => applyMessage(d, m) })
        },
      }),
    [main],
  )

  useEffect(() => {
    if (!main) return
    const unlock = () => unlockAlerts(stateRef.current.settings)
    window.addEventListener('pointerdown', unlock)
    window.addEventListener('keydown', unlock)
    return () => {
      window.removeEventListener('pointerdown', unlock)
      window.removeEventListener('keydown', unlock)
    }
  }, [main])

  useEffect(() => {
    if (!main) return
    const r = state.route
    const hash =
      r.name === 'workspace'
        ? `#/workspace/${r.id}`
        : r.name === 'settings'
          ? `#/settings/${r.section}`
          : r.name === 'finished'
            ? `#/finished${r.id ? `/${r.id}` : ''}`
            : r.name === 'routines' || r.name === 'conductor'
              ? `#/${r.name}`
              : '#/'
    if (window.location.hash !== hash) window.history.replaceState(null, '', hash)
  }, [state.route, main])

  useEffect(() => {
    if (!main) return
    try {
      localStorage.setItem('aidle-panels', JSON.stringify(state.panels))
    } catch {
      /* ignora */
    }
  }, [state.panels, main])

  // As preferências e o tema que as janelas já conhecem: só o que muda aqui é gravado e avisado,
  // para uma janela não passar por cima do que a outra acabou de mudar.
  const shared = useRef<string>(null)
  shared.current ??= JSON.stringify({ settings: state.settings, theme: state.theme })
  useEffect(() => {
    document.documentElement.dataset.motion = state.settings.reduceMotion ? 'reduced' : 'full'
    const prefs = JSON.stringify({ settings: state.settings, theme: state.theme })
    if (prefs === shared.current) return
    shared.current = prefs
    saveSettings(state.settings)
    announcePrefs(prefs)
  }, [state.settings, state.theme])
  useEffect(
    () =>
      on<string>(PREFS, (prefs) => {
        if (prefs === shared.current) return
        shared.current = prefs
        const { settings, theme } = JSON.parse(prefs) as { settings: Settings; theme: Theme }
        saveSettings(settings)
        dispatch({ type: 'set', patch: { settings, theme } })
      }),
    [],
  )

  const { accent, glass, glassTint } = state.settings
  useEffect(() => applyAppearance({ accent, glass, glassTint }, main), [accent, glass, glassTint, main])

  useEffect(() => {
    document.documentElement.dataset.theme = state.theme
    // No app, a barra de título do sistema acompanha o tema.
    if (desktop && main) void getCurrentWindow().setTheme(state.theme)
    try {
      localStorage.setItem('aidle-theme', state.theme)
    } catch {
      /* ignora */
    }
  }, [state.theme, main])

  const actions = useMemo<Actions>(() => {
    const data = (update: (d: ServerData) => ServerData) => dispatch({ type: 'data', update })
    const fail = (e: unknown) => dispatch({ type: 'set', patch: { error: message(e) } })
    const setFiles = (workspaceId: string, tabs: State['files'][string], pane?: State['pane']) =>
      dispatch({
        type: 'set',
        patch: { files: { ...stateRef.current.files, [workspaceId]: tabs }, ...(pane && { pane }) },
      })

    const createSession = async (workspaceId: string, draft: Draft, title?: string) => {
      const session = await api.createSession(workspaceId, {
        model: draft.model || undefined,
        effort: draft.effort || undefined,
        permissionMode: draft.permissionMode,
        title,
      })
      opened.current.add(session.id)
      data((d) => upsertSession(d, session))
      dispatch({ type: 'history', sessionId: session.id })
      dispatch({ type: 'select', workspaceId, sessionId: session.id })
      return session
    }
    const defaults = (): Draft => ({
      model: stateRef.current.settings.defaultModel,
      permissionMode: stateRef.current.settings.defaultMode,
      effort: stateRef.current.settings.defaultEffort,
    })
    const patchSession = (sessionId: string, patch: SessionPatchBody) =>
      void api.updateSession(sessionId, patch).then((s) => data((d) => upsertSession(d, s)), fail)

    const deleteSession = async (sessionId: string) => {
      await api.deleteSession(sessionId)
      opened.current.delete(sessionId)
      data((d) => removeSession(d, sessionId))
      dispatch({ type: 'set', patch: { dialog: null } })
    }

    const send: Actions['send'] = async (workspaceId, sessionId, text, draft, files = []) => {
      try {
        // Os anexos vão antes: se um falhar, não sobra sessão vazia.
        const saved = await Promise.all(files.map((f) => api.attach(workspaceId, f)))
        const body = withAttachments(text, saved.map((a) => a.path))
        const title = titleFrom(text || files[0]?.name || '')
        const existing = sessionId ? stateRef.current.sessions[sessionId] : undefined
        const id = existing?.id ?? (await createSession(workspaceId, draft ?? defaults(), title)).id
        await api.sendMessage(id, body)
        if (existing && !existing.title) patchSession(id, { title })
        return true
      } catch (e) {
        fail(e)
        return false
      }
    }

    const showChat = (workspaceId: string) =>
      setFiles(workspaceId, { ...(stateRef.current.files[workspaceId] ?? noTabs), active: null }, 'chat')

    return {
      openConductor: async () => {
        const { name, workspace, session } = await api.conductor()
        // o que já chegou pelo WebSocket é mais novo que esta resposta
        data((d) => (d.sessions[session.id] ? d : upsertSession(d, session)))
        dispatch({ type: 'set', patch: { conductor: { name, workspace, sessionId: session.id } } })
      },
      deleteSession,
      askDeleteSession: (sessionId) =>
        void api
          .history(sessionId)
          .then((events) => {
            const messages = events.filter((e) => e.type === 'user_message' || e.type === 'assistant_message').length
            if (!events.length) return deleteSession(sessionId)
            dispatch({ type: 'set', patch: { dialog: { type: 'delete-session', sessionId, messages } } })
          })
          .catch(fail),

      setPane: (pane) => dispatch({ type: 'set', patch: { pane } }),
      openFile: (workspaceId, path, keep) => {
        const tabs = stateRef.current.files[workspaceId] ?? noTabs
        let { open, preview } = tabs
        if (open.includes(path)) {
          if (keep && preview === path) preview = null
        } else if (keep || !stateRef.current.settings.previewTabs) {
          open = [...open, path]
        } else {
          open = preview && open.includes(preview) ? open.map((p) => (p === preview ? path : p)) : [...open, path]
          preview = path
        }
        setFiles(workspaceId, { open, preview, active: path }, 'chat')
      },
      openInEditor: (workspaceId, editor) => void api.openWorkspace(workspaceId, editor).catch(fail),
      closeFile: (workspaceId, path) => {
        const tabs = stateRef.current.files[workspaceId]
        if (!tabs) return
        const open = tabs.open.filter((p) => p !== path)
        // Fechar a aba ativa mostra a vizinha; sem vizinha, a conversa.
        const next = open[Math.min(tabs.open.indexOf(path), open.length - 1)] ?? null
        const preview = tabs.preview === path ? null : tabs.preview
        setFiles(workspaceId, { open, preview, active: tabs.active === path ? next : tabs.active })
      },
      showPr: (workspaceId) =>
        setFiles(workspaceId, { ...(stateRef.current.files[workspaceId] ?? noTabs), active: PR_TAB }, 'chat'),
      setPull: (workspaceId, status) =>
        dispatch({ type: 'pull', workspaceId, status }),
      refreshPull: (workspaceId) =>
        void pulls.status(workspaceId).then(
          (status) => dispatch({ type: 'pull', workspaceId, status }),
          () => {},
        ),
      showChat,
      addComment: (comment) =>
        dispatch({
          type: 'set',
          patch: { comments: [...stateRef.current.comments, { ...comment, id: crypto.randomUUID() }] },
        }),
      removeComment: (id) =>
        dispatch({ type: 'set', patch: { comments: stateRef.current.comments.filter((c) => c.id !== id) } }),

      setTheme: (theme) => dispatch({ type: 'set', patch: { theme } }),
      go: (route) => {
        if (main) dispatch({ type: 'route', route })
        else void pet.openMain({ route }).catch(fail)
      },
      travel: (delta) => dispatch({ type: 'travel', delta }),
      togglePanel: (side) => dispatch({ type: 'panel', side }),
      goBack: () => dispatch({ type: 'route', route: stateRef.current.backTo }),
      setSettings: (patch) => dispatch({ type: 'set', patch: { settings: { ...stateRef.current.settings, ...patch } } }),
      openDialog: (dialog) => dispatch({ type: 'set', patch: { dialog } }),
      openSidebar: (sidebarOpen) => dispatch({ type: 'set', patch: { sidebarOpen } }),
      dismissError: () => dispatch({ type: 'set', patch: { error: null } }),
      selectSession: (workspaceId, sessionId) => {
        if (main) dispatch({ type: 'select', workspaceId, sessionId })
        else void pet.openMain({ route: { name: 'workspace', id: workspaceId }, sessionId }).catch(fail)
      },

      loadHistory: (sessionId) => {
        if (opened.current.has(sessionId)) return
        opened.current.add(sessionId)
        api.history(sessionId).then(
          (events) => {
            data((d) => addEvents(d, sessionId, events))
            dispatch({ type: 'history', sessionId })
          },
          (e) => {
            opened.current.delete(sessionId)
            fail(e)
          },
        )
      },

      newSession: (workspaceId) => void createSession(workspaceId, defaults()).catch(fail),

      send,

      stop: (sessionId) => void api.cancel(sessionId).catch(fail),
      respond: (sessionId, requestId, body) => api.respond(sessionId, requestId, body).catch(fail),
      setMode: (sessionId, permissionMode) => patchSession(sessionId, { permissionMode }),
      setModel: (sessionId, model) => patchSession(sessionId, { model: model || null }),
      setEffort: (sessionId, effort) => patchSession(sessionId, { effort: effort || null }),
      setStatus: (workspaceId, status) =>
        void api.setStatus(workspaceId, status).then((w) => data((d) => upsertWorkspace(d, w)), fail),
      setSection: (workspaceId, sectionId) =>
        void api.setSection(workspaceId, sectionId).then((w) => data((d) => upsertWorkspace(d, w)), fail),
      // A lista de seções chega pelo WebSocket (`sections.changed`).
      addSection: async (workspaceId, name) => {
        const section = await api.createSection(name)
        if (!workspaceId) return
        const w = await api.setSection(workspaceId, section.id)
        data((d) => upsertWorkspace(d, w))
      },
      renameSection: (sectionId, name) => api.renameSection(sectionId, name),
      deleteSection: (sectionId) => void api.deleteSection(sectionId).catch(fail),
      continueWorkspace: async (workspaceId) => {
        try {
          const number = stateRef.current.pulls[workspaceId]?.pr?.number
          const { workspace, warning } = await api.continueWorkspace(workspaceId)
          data((d) => upsertWorkspace(d, workspace))
          const note = `The pull request #${number} is merged, and you've been switched to a new branch ${workspace.branch} off ${workspace.baseBranch}.\n`
          const file = new File([note], 'Branch-continued.md', { type: 'text/markdown' })
          const rest = { ...stateRef.current.pulls }
          delete rest[workspaceId]
          dispatch({
            type: 'set',
            patch: { pulls: rest, handoff: { ...stateRef.current.handoff, [workspaceId]: { files: [file] } }, error: warning },
          })
          showChat(workspaceId)
        } catch (e) {
          fail(e)
        }
      },
      askPr: async (workspaceId, ask) => {
        const workspace = stateRef.current.workspaces.find((w) => w.id === workspaceId)
        if (!workspace) return
        const { text, file } = prRequest(ask, workspace)
        const list = sessionsOf(workspaceId, stateRef.current.sessions)
        const session = list.find((s) => s.id === stateRef.current.activeSession[workspaceId]) ?? list.at(-1)
        showChat(workspaceId)
        await send(workspaceId, session?.id, text, undefined, [file])
      },
      draftPr: (workspaceId) => {
        const workspace = stateRef.current.workspaces.find((w) => w.id === workspaceId)
        if (!workspace) return
        const { text, file } = prRequest('create', workspace)
        const handoff = { ...stateRef.current.handoff, [workspaceId]: { files: [file], text: `${text}. ` } }
        dispatch({ type: 'set', patch: { handoff } })
        showChat(workspaceId)
      },
      takeHandoff: (workspaceId) => {
        const handoff = { ...stateRef.current.handoff }
        delete handoff[workspaceId]
        dispatch({ type: 'set', patch: { handoff } })
      },
      retrySetup: (workspaceId) =>
        void api.retrySetup(workspaceId).then((w) => data((d) => upsertWorkspace(d, w)), fail),

      createWorkspace: async (body) => {
        const workspace = await api.createWorkspace(body)
        // O WebSocket pode já ter trazido um estado mais novo: não o sobrescreve.
        data((d) => (d.workspaces.some((w) => w.id === workspace.id) ? d : upsertWorkspace(d, workspace)))
        dispatch({ type: 'set', patch: { dialog: null } })
        dispatch({ type: 'route', route: { name: 'workspace', id: workspace.id } })
      },

      archiveWorkspace: async (workspaceId, force, complete = false) => {
        const { workspace, warning } = await api.archive(workspaceId, force, complete)
        data((d) => upsertWorkspace(d, workspace))
        dispatch({ type: 'set', patch: { dialog: null, error: warning } })
        // Com o PR mergeado ou marcada como concluída, a atividade foi finalizada: mostra o resumo dela.
        dispatch({
          type: 'route',
          route:
            workspace.pullRequest?.state === 'merged' || workspace.status === 'done'
              ? { name: 'finished', id: workspace.id, celebrate: true }
              : { name: 'overview' },
        })
      },

      // Repositórios não geram eventos no WebSocket: o estado vem da resposta.
      addRepository: async (path) => {
        const repo = await api.addRepository(path)
        data((d) => ({ ...d, repositories: [...d.repositories.filter((r) => r.id !== repo.id), repo] }))
        dispatch({ type: 'set', patch: { dialog: null } })
      },
      updateRepository: async (id, patch) => {
        const repo = await api.updateRepository(id, patch)
        data((d) => ({ ...d, repositories: d.repositories.map((r) => (r.id === id ? repo : r)) }))
      },
      removeRepository: async (id) => {
        await api.removeRepository(id)
        data((d) => ({ ...d, repositories: d.repositories.filter((r) => r.id !== id) }))
        dispatch({ type: 'route', route: { name: 'settings', section: 'general' } })
      },
    }
  }, [main])

  // O que o mascote (ou o menu dele) pede à janela principal.
  useEffect(() => {
    if (!main) return
    const navigate = (to: Navigation | null) => {
      if (!to || !isRoute(to.route)) return
      dispatch({ type: 'route', route: to.route })
      if (to.route.name === 'workspace' && to.sessionId)
        dispatch({ type: 'select', workspaceId: to.route.id, sessionId: to.sessionId })
    }
    // Uma janela recriada busca o que pediram antes de ela existir.
    void pet.takeNavigation().then(navigate, () => {})
    const stopNavigate = on<Navigation>('main:navigate', navigate)
    const stopVisible = on<boolean>('pet:visible', (visible) =>
      dispatch({ type: 'pet', visible }),
    )
    return () => {
      stopNavigate()
      stopVisible()
    }
  }, [main])

  const { petShow, petShortcut } = state.settings
  useEffect(() => {
    if (!main || !desktop) return
    pet.setVisible(petShow).then(
      () => dispatch({ type: 'set', patch: { petVisible: petShow } }),
      (e) => dispatch({ type: 'set', patch: { error: message(e) } }),
    )
  }, [petShow, main])
  useEffect(() => {
    if (!main || !desktop) return
    // Sem o mascote na tela não há atalho: desligado, o app não prende tecla nenhuma.
    pet.setShortcut(petShow ? petShortcut || null : null).then(
      () => dispatch({ type: 'set', patch: { shortcutError: null } }),
      (e) => dispatch({ type: 'set', patch: { shortcutError: message(e) } }),
    )
  }, [petShortcut, petShow, main])

  // O nome do conductor aparece na sidebar antes de a tela dele ser aberta. Um daemon que não o
  // conhece só fica sem a entrada com nome; o erro aparece na tela dele.
  useEffect(() => {
    if (state.connection === 'online') actions.openConductor().catch(() => {})
  }, [state.connection, actions])

  return <Ctx.Provider value={{ state, actions }}>{children}</Ctx.Provider>
}
