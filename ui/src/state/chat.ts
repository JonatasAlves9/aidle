// SPDX-License-Identifier: AGPL-3.0-or-later
// Transforma os eventos gravados de uma sessão (mais o texto em streaming) nas linhas do chat.
import type { Session, SessionEvent } from '../types'
import { tokens } from './format'

export type PermissionItem = {
  kind: 'permission'
  id: string
  requestId: string
  tool: string
  input: Record<string, unknown>
  /** Regra que "Always allow" aplicaria, ex.: `Bash(touch ola.txt)`. */
  rule?: string
  status: 'pending' | 'allowed' | 'denied' | 'expired'
  always?: boolean
  /** Respostas dadas a uma pergunta do agente. */
  answers?: Record<string, string>
  /** Por que o daemon anulou um pedido dele. */
  reason?: string
}

export type ToolItem = {
  kind: 'tool'
  id: string
  name: string
  summary: string
  status: 'running' | 'done' | 'error' | 'denied'
  output?: string
  /** Arquivo de `.context/` que a ferramenta gravou. */
  file?: string
}

/** Chamada a uma ferramenta do MCP do Aidle: pode virar um cartão de tarefa. */
export type TaskItem = Omit<ToolItem, 'kind'> & { kind: 'task'; input?: unknown }

/** Um workspace e uma sessão citados por uma ferramenta ou por um aviso do daemon. */
export type TaskRef = { workspaceId?: string; sessionId?: string }

export type ChatItem =
  /** Aviso do daemon ao conductor sobre as tarefas dele; `note` só quando não há o que mostrar. */
  | { kind: 'update'; id: string; tasks: TaskRef[]; note?: string }
  | TaskItem
  | { kind: 'user'; id: string; text: string }
  | { kind: 'assistant'; id: string; text: string; streaming?: boolean }
  | { kind: 'note'; id: string; text: string; tone?: 'negative' }
  | ToolItem
  | PermissionItem

type Payload = Record<string, unknown>

const asObject = (v: unknown): Payload => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Payload) : {})
const asString = (v: unknown): string => (typeof v === 'string' ? v : '')

export const AIDLE_TOOL = 'mcp__aidle__'

/** Pedido do daemon: o conductor quer mandar uma mensagem a uma sessão em modo automático. */
export const SEND_TOOL = 'SendToAutomaticSession'

/** Mensagem que o daemon escreveu para o conductor, e não o usuário. */
export const isTaskUpdate = (payload: unknown): boolean => asObject(payload).source === 'task_update'

/** O `/compact` que o daemon manda sozinho quando o contexto do conductor está quase cheio. */
export const isAutoCompact = (payload: unknown): boolean => asObject(payload).source === 'auto_compact'

/** Qualquer mensagem escrita pelo daemon (tem `source`): não é algo que o usuário digitou. */
export const isFromDaemon = (payload: unknown): boolean => typeof asObject(payload).source === 'string'

/** Os ids de um objeto qualquer; `null` se não houver nenhum. */
export function taskRef(value: unknown): TaskRef | null {
  const o = asObject(value)
  const workspaceId = asString(o.workspaceId) || undefined
  const sessionId = asString(o.sessionId) || undefined
  return workspaceId || sessionId ? { workspaceId, sessionId } : null
}

function taskUpdate(id: string, p: Payload): ChatItem {
  const tasks = (Array.isArray(p.tasks) ? p.tasks : []).map(taskRef).filter((t) => t !== null)
  const note = tasks.length ? undefined : asString(p.text).trim().split('\n')[0]
  return { kind: 'update', id, tasks, note }
}

/** Caminhos dentro do worktree aparecem relativos a ele. No macOS o agente pode vê-lo em `/private`. */
export const relative = (text: string, root: string): string =>
  text.replaceAll(`/private${root}/`, '').replaceAll(`${root}/`, '')

/** `.context/` do usuário (anexos) não é artifact do agente. */
export const isArtifactPath = (path: string) => path.startsWith('.context/') && !path.startsWith('.context/attachments/')

/** O arquivo que um `Write` grava dentro de `.context/` (relativo ao worktree), se for esse o caso. */
function writtenFile(tool: string, input: unknown, root: string): string | undefined {
  if (tool !== 'Write') return undefined
  const path = relative(asString(asObject(input).file_path), root)
  return isArtifactPath(path) ? path : undefined
}

/** Caminhos de `.context/` citados num texto, na ordem, sem repetir. */
export function mentionedPaths(text: string): string[] {
  const found = text.match(/\.context\/[^\s`'"()<>[\]]+/g) ?? []
  return [...new Set(found.map((p) => p.replace(/[.,;:!?]+$/, '')))]
}

export function summarize(input: unknown): string {
  const o = asObject(input)
  for (const key of ['command', 'file_path', 'path', 'pattern', 'url', 'query', 'description', 'prompt']) {
    if (typeof o[key] === 'string') return o[key]
  }
  return Object.keys(o).length ? JSON.stringify(o) : ''
}

/** Só as regras `addRules` são aplicadas pelo daemon, e valem para a sessão. */
export function ruleFrom(suggestions: unknown): string | undefined {
  if (!Array.isArray(suggestions)) return undefined
  const rules = suggestions
    .map(asObject)
    .filter((s) => s.type === 'addRules' && Array.isArray(s.rules))
    .flatMap((s) => (s.rules as unknown[]).map(asObject))
    .map((r) => (r.ruleContent ? `${asString(r.toolName)}(${asString(r.ruleContent)})` : asString(r.toolName)))
    .filter(Boolean)
  return rules.length ? rules.join(', ') : undefined
}

export function permissionItem(event: SessionEvent): PermissionItem {
  const p = asObject(event.payload)
  return {
    kind: 'permission',
    id: String(event.id),
    requestId: asString(p.requestId),
    tool: asString(p.toolName),
    input: asObject(p.input),
    rule: ruleFrom(p.suggestions),
    status: 'pending',
  }
}

function contextNote(p: Payload): string {
  if (p.kind === 'memory') {
    const notes = Array.isArray(p.notes) ? p.notes.map(asObject) : []
    const where = [...new Set(notes.map((n) => asString(n.workspace)))].filter(Boolean).join(', ')
    const count = `${notes.length} ${notes.length === 1 ? 'note' : 'notes'}`
    return where ? `Memory: Claude was given ${count} from earlier work (${where}).` : `Memory: Claude was given ${count} from earlier work.`
  }
  if (p.kind === 'cleared') return 'Context cleared. Claude no longer remembers the messages above.'
  const how = p.automatic ? 'Context compacted automatically' : 'Context compacted'
  return typeof p.preTokens === 'number' && typeof p.postTokens === 'number'
    ? `${how}: ${tokens(p.preTokens)} → ${tokens(p.postTokens)} tokens.`
    : `${how}.`
}

export function buildChat(events: SessionEvent[], state: Session['state'], liveText: string, root: string): ChatItem[] {
  const items: ChatItem[] = []
  const tools = new Map<string, ToolItem | TaskItem>()
  const permissions = new Map<string, PermissionItem>()
  /** Ferramentas esperando decisão: o cartão de permissão fala por elas. */
  const asking = new Map<string, string>()

  for (const event of events) {
    const p = asObject(event.payload)
    const id = String(event.id)
    switch (event.type) {
      case 'user_message':
        if (isTaskUpdate(p)) items.push(taskUpdate(id, p))
        else if (isAutoCompact(p))
          items.push({ kind: 'note', id, text: 'Compacting the conversation: the context is nearly full.' })
        else items.push({ kind: 'user', id, text: asString(p.text) })
        break
      case 'assistant_message':
        if (asString(p.text).trim()) items.push({ kind: 'assistant', id, text: asString(p.text) })
        break
      case 'tool_use': {
        const tool: ToolItem | TaskItem = {
          kind: asString(p.name).startsWith(AIDLE_TOOL) ? 'task' : 'tool',
          id,
          name: asString(p.name),
          summary: relative(summarize(p.input), root),
          status: 'running',
          file: writtenFile(asString(p.name), p.input, root),
          input: p.input,
        }
        tools.set(asString(p.toolUseId), tool)
        items.push(tool)
        break
      }
      case 'tool_result': {
        const tool = tools.get(asString(p.toolUseId))
        if (!tool) break
        if (tool.status !== 'denied') tool.status = p.isError ? 'error' : 'done'
        tool.output = relative(asString(p.content), root).trimEnd()
        break
      }
      case 'permission_request': {
        const item = permissionItem(event)
        permissions.set(item.requestId, item)
        asking.set(item.requestId, asString(p.toolUseId))
        items.push(item)
        break
      }
      case 'permission_resolved': {
        const requestId = asString(p.requestId)
        const item = permissions.get(requestId)
        const decision = asString(p.decision)
        if (!item) {
          // Decidido pelos guardrails, sem cartão: só o que foi recusado merece aparecer.
          if (p.auto && decision === 'deny') items.push({ kind: 'note', id, text: asString(p.reason), tone: 'negative' })
          break
        }
        item.status = decision === 'deny' ? 'denied' : decision === 'expired' ? 'expired' : 'allowed'
        item.always = decision === 'always'
        item.reason = asString(p.reason) || undefined
        if (p.answers) item.answers = asObject(p.answers) as Record<string, string>
        const tool = tools.get(asking.get(requestId) ?? '')
        if (tool) {
          if (item.status !== 'allowed') tool.status = 'denied'
          // A ferramenta só roda depois da resposta: mostra-a abaixo do cartão.
          items.splice(items.indexOf(tool), 1)
          items.splice(items.indexOf(item) + 1, 0, tool)
        }
        asking.delete(requestId)
        break
      }
      case 'status':
        items.push({
          kind: 'note',
          id,
          text:
            p.state === 'cancelled'
              ? 'Stopped.'
              : p.reason === 'daemon_restarted'
                ? 'Interrupted: the daemon restarted.'
                : 'Interrupted.',
        })
        break
      case 'context':
        items.push({ kind: 'note', id, text: contextNote(p) })
        break
      case 'error':
        items.push({ kind: 'note', id, text: asString(p.message), tone: 'negative' })
        break
      case 'usage':
        break
    }
  }

  const busy = state === 'running' || state === 'waiting_for_user'
  if (!busy) for (const tool of tools.values()) if (tool.status === 'running') tool.status = 'error'
  if (liveText) items.push({ kind: 'assistant', id: 'live', text: liveText, streaming: true })

  const hidden = new Set([...asking.values()].map((toolUseId) => tools.get(toolUseId)))
  return items.filter((item) => (item.kind !== 'tool' && item.kind !== 'task') || !hidden.has(item))
}
