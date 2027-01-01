// SPDX-License-Identifier: AGPL-3.0-or-later
// Cliente REST do daemon (ver docs/api.md).
import { authHeaders, desktop, httpUrl, socketUrl } from './connection'
import type { RepoConfigDto } from './generated/RepoConfigDto'
import type { CharacterDocument } from './generated/CharacterDocument'
import type { CuriosityDto } from './generated/CuriosityDto'
import type { CharacterSummaryDto } from './generated/CharacterSummaryDto'
import type { SearchHitDto } from './generated/SearchHitDto'
import type { SectionDto } from './generated/SectionDto'
import type { CatalogDto } from './generated/CatalogDto'
import type { McpScopeDto } from './generated/McpScopeDto'
import type { McpServerBody } from './generated/McpServerBody'
import type { ArchiveResponse } from './generated/ArchiveResponse'
import type { WorkspaceHistoryDto } from './generated/WorkspaceHistoryDto'
import type { AttachmentDto } from './generated/AttachmentDto'
import type { ContinueResponse } from './generated/ContinueResponse'
import type { ArtifactDto } from './generated/ArtifactDto'
import type { ExportedDto } from './generated/ExportedDto'
import type { ChangeDto } from './generated/ChangeDto'
import type { ConductorResponse } from './generated/ConductorResponse'
import type { CreateSessionBody } from './generated/CreateSessionBody'
import type { CreateWorkspaceBody } from './generated/CreateWorkspaceBody'
import type { EditorDto } from './generated/EditorDto'
import type { FileContentDto } from './generated/FileContentDto'
import type { FileDiffDto } from './generated/FileDiffDto'
import type { PermissionBody } from './generated/PermissionBody'
import type { RequirementsDto } from './generated/RequirementsDto'
import type { RepositoryDto } from './generated/RepositoryDto'
import type { RoutineBody } from './generated/RoutineBody'
import type { RoutineDto } from './generated/RoutineDto'
import type { RoutineRunDto } from './generated/RoutineRunDto'
import type { RepositoryPatchBody } from './generated/RepositoryPatchBody'
import type { SessionDto } from './generated/SessionDto'
import type { SessionEventDto } from './generated/SessionEventDto'
import type { SessionPatchBody } from './generated/SessionPatchBody'
import type { SnapshotDto } from './generated/SnapshotDto'
import type { WorkspaceDto } from './generated/WorkspaceDto'
import type { SetupLogDto } from './generated/SetupLogDto'
import type { TerminalDto } from './generated/TerminalDto'
import type { MergeBody } from './generated/MergeBody'
import type { PullRequestStatusDto } from './generated/PullRequestStatusDto'

export type RemoteSettings = { lan: boolean; tailscale: boolean }
export type RemoteDevice = { id: string; name: string; created_at: string; last_seen: string | null }
export type RemoteStatus = {
  settings: RemoteSettings
  running: boolean
  port: number | null
  lan_url: string | null
  tailscale: { installed: boolean; url: string | null; error: string | null }
  devices: RemoteDevice[]
}
export type RemotePairing = { payload: string; code: string; expires_in_secs: number; urls: string[] }

export class ApiError extends Error {
  status: number
  constructor(status: number, message: string) {
    super(message)
    this.status = status
  }
}

const UNREACHABLE = "Can't reach the Aidle daemon. Is it running?"

// Rota que o daemon não conhece: ele respondeu, mas é mais antigo que a UI.
const OUTDATED = desktop
  ? 'The Aidle daemon is from an older version. Once your agents finish, quit Aidle and open it again.'
  : 'The Aidle daemon is from an older version. Restart it.'

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  let res: Response
  // Um arquivo vai como está; o resto, em JSON.
  const file = body instanceof Blob
  try {
    res = await fetch(httpUrl(path), {
      method,
      headers: {
        ...authHeaders(),
        ...(body !== undefined && { 'content-type': file ? 'application/octet-stream' : 'application/json' }),
      },
      body: body === undefined ? undefined : file ? body : JSON.stringify(body),
    })
  } catch {
    throw new ApiError(0, UNREACHABLE)
  }
  const text = await res.text()
  let data: unknown
  try {
    data = text ? JSON.parse(text) : undefined
  } catch {
    data = undefined
  }
  if (!res.ok) {
    const message = (data as { error?: { message?: string } } | undefined)?.error?.message
    // Sem corpo de erro do daemon, quem respondeu foi o proxy: o daemon está fora.
    // O daemon escreve as mensagens em minúsculas, no costume do Rust.
    const shown = message && message[0].toUpperCase() + message.slice(1)
    // O 404 de um recurso que não existe vem com mensagem; sem ela, é a rota que falta.
    const fallback = res.status === 404 || res.status === 405 ? OUTDATED : `${UNREACHABLE} (HTTP ${res.status})`
    throw new ApiError(res.status, shown ?? fallback)
  }
  return data as T
}

const id = encodeURIComponent
/** O maior `limit` que o daemon aceita. */
const PAGE = 2000

export const api = {
  health: () => request<{ status: string; version: string }>('GET', '/health'),
  snapshot: () => request<SnapshotDto>('GET', '/snapshot'),
  remote: () => request<RemoteStatus>('GET', '/remote'),
  setRemote: (settings: RemoteSettings) => request<RemoteStatus>('PUT', '/remote', settings),
  remotePairing: () => request<RemotePairing>('POST', '/remote/pairing'),
  revokeDevice: (id: string) => request<void>('DELETE', `/remote/devices/${encodeURIComponent(id)}`),
  requirements: () => request<RequirementsDto>('GET', '/requirements'),
  conductor: () => request<ConductorResponse>('POST', '/conductor'),

  editors: () => request<EditorDto[]>('GET', '/editors'),
  openWorkspace: (ws: string, editor: string) => request<void>('POST', `/workspaces/${id(ws)}/open`, { editor }),

  finished: () => request<WorkspaceHistoryDto[]>('GET', '/history'),
  /** Fatos do dia ("Neste dia" da Wikipedia), no idioma pedido. */
  curiosities: (lang: string, month: number, day: number) =>
    request<CuriosityDto[]>('GET', `/curiosities?lang=${encodeURIComponent(lang)}&month=${month}&day=${day}`),
  search: (q: string) => request<SearchHitDto[]>('GET', `/search?q=${encodeURIComponent(q)}`),

  addRepository: (path: string) => request<RepositoryDto>('POST', '/repositories', { path }),
  updateRepository: (repo: string, patch: RepositoryPatchBody) =>
    request<RepositoryDto>('PATCH', `/repositories/${id(repo)}`, patch),
  removeRepository: (repo: string) => request<void>('DELETE', `/repositories/${id(repo)}`),

  branches: (repo: string) => request<string[]>('GET', `/repositories/${id(repo)}/branches`),

  createWorkspace: (body: CreateWorkspaceBody) => request<WorkspaceDto>('POST', '/workspaces', body),
  setStatus: (ws: string, status: WorkspaceDto['status']) =>
    request<WorkspaceDto>('PATCH', `/workspaces/${id(ws)}`, { status }),
  setSection: (ws: string, sectionId: string | null) =>
    request<WorkspaceDto>('PATCH', `/workspaces/${id(ws)}`, { sectionId }),
  createSection: (name: string) => request<SectionDto>('POST', '/sections', { name }),
  renameSection: (section: string, name: string) => request<void>('PATCH', `/sections/${id(section)}`, { name }),
  deleteSection: (section: string) => request<void>('DELETE', `/sections/${id(section)}`),
  retrySetup: (ws: string) => request<WorkspaceDto>('POST', `/workspaces/${id(ws)}/retry-setup`),
  continueWorkspace: (ws: string) => request<ContinueResponse>('POST', `/workspaces/${id(ws)}/continue`),
  archive: (ws: string, force: boolean, complete = false) =>
    request<ArchiveResponse>('POST', `/workspaces/${id(ws)}/archive`, { force, complete }),

  /** Guarda o arquivo no worktree e devolve o caminho que o agente vai ler. */
  attach: (ws: string, file: File) =>
    request<AttachmentDto>('POST', `/workspaces/${id(ws)}/attachments?name=${encodeURIComponent(file.name)}`, file),

  createSession: (ws: string, body: CreateSessionBody) =>
    request<SessionDto>('POST', `/workspaces/${id(ws)}/sessions`, body),
  updateSession: (session: string, patch: SessionPatchBody) =>
    request<SessionDto>('PATCH', `/sessions/${id(session)}`, patch),
  deleteSession: (session: string) => request<void>('DELETE', `/sessions/${id(session)}`),
  sendMessage: (session: string, text: string) => request<void>('POST', `/sessions/${id(session)}/messages`, { text }),
  cancel: (session: string) => request<void>('POST', `/sessions/${id(session)}/cancel`),
  respond: (session: string, requestId: string, body: PermissionBody) =>
    request<void>('POST', `/sessions/${id(session)}/permissions/${id(requestId)}`, body),

  /** Todo o histórico da sessão, página por página. */
  async history(session: string): Promise<SessionEventDto[]> {
    const all: SessionEventDto[] = []
    let after = 0
    for (;;) {
      const page = await request<SessionEventDto[]>(
        'GET',
        `/sessions/${id(session)}/events?afterId=${after}&limit=${PAGE}`,
      )
      all.push(...page)
      if (page.length < PAGE) return all
      after = page[page.length - 1].id
    }
  },
}

const ws = (workspace: string) => `/workspaces/${id(workspace)}`
const at = (path: string) => `?path=${encodeURIComponent(path)}`

/** Leitura do worktree de um workspace. */
export const worktree = {
  changes: (workspace: string) => request<ChangeDto[]>('GET', `${ws(workspace)}/changes`),
  diff: (workspace: string, path: string) => request<FileDiffDto>('GET', `${ws(workspace)}/diff${at(path)}`),
  files: (workspace: string) => request<string[]>('GET', `${ws(workspace)}/files`),
  file: (workspace: string, path: string) => request<FileContentDto>('GET', `${ws(workspace)}/file${at(path)}`),
  artifacts: (workspace: string) => request<ArtifactDto[]>('GET', `${ws(workspace)}/artifacts`),
  /** Copia o artifact para a pasta Downloads. */
  exportArtifact: (workspace: string, path: string) =>
    request<ExportedDto>('POST', `${ws(workspace)}/artifacts/export${at(path)}`),
}

export const catalogs = {
  get: (workspace: string, refresh: boolean) =>
    request<CatalogDto>('GET', `${ws(workspace)}/catalog?refresh=${refresh}`),
  addMcp: (workspace: string, body: McpServerBody) => request<void>('POST', `${ws(workspace)}/mcp`, body),
  removeMcp: (workspace: string, name: string, scope: McpScopeDto) =>
    request<void>('DELETE', `${ws(workspace)}/mcp/${id(name)}?scope=${scope}`),
}

export const terminals = {
  list: (workspace: string) => request<TerminalDto[]>('GET', `${ws(workspace)}/terminals`),
  /** `name` é o do script, quando `kind` é `script`. */
  create: (workspace: string, kind: TerminalDto['kind'], name?: string) =>
    request<TerminalDto>('POST', `${ws(workspace)}/terminals`, name ? { kind, name } : { kind }),
  remove: (terminal: string) => request<void>('DELETE', `/terminals/${id(terminal)}`),
  stop: (terminal: string) => request<void>('POST', `/terminals/${id(terminal)}/stop`),
  config: (workspace: string) => request<RepoConfigDto>('GET', `${ws(workspace)}/config`),
  trustConfig: (workspace: string, content: string) =>
    request<RepoConfigDto>('POST', `${ws(workspace)}/config/trust`, { content }),
  setupLog: (workspace: string) => request<SetupLogDto>('GET', `${ws(workspace)}/setup-log`),
  socket: (terminal: string) => socketUrl(`/terminals/${id(terminal)}/ws`),
}

export const pulls = {
  status: (workspace: string) => request<PullRequestStatusDto>('GET', `${ws(workspace)}/pr`),
  merge: (workspace: string, body: MergeBody) =>
    request<PullRequestStatusDto>('POST', `${ws(workspace)}/pr/merge`, body),
}

export const characters = {
  list: () => request<CharacterSummaryDto[]>('GET', '/characters'),
  get: (character: string) => request<CharacterDocument>('GET', `/characters/${id(character)}`),
  /** O arquivo vai como está: quem valida é o daemon. */
  put: (character: string, file: Blob) => request<void>('PUT', `/characters/${id(character)}`, file),
  remove: (character: string) => request<void>('DELETE', `/characters/${id(character)}`),
  setActive: (character: string) => request<void>('PUT', '/characters/active', { id: character }),
  export: (character: string) => request<ExportedDto>('POST', `/characters/${id(character)}/export`),
}

export const routines = {
  list: () => request<RoutineDto[]>('GET', '/routines'),
  create: (body: RoutineBody) => request<RoutineDto>('POST', '/routines', body),
  update: (routine: string, body: RoutineBody) => request<RoutineDto>('PATCH', `/routines/${id(routine)}`, body),
  remove: (routine: string) => request<void>('DELETE', `/routines/${id(routine)}`),
  run: (routine: string) => request<RoutineRunDto>('POST', `/routines/${id(routine)}/run`),
  runs: (routine: string) => request<RoutineRunDto[]>('GET', `/routines/${id(routine)}/runs`),
}
