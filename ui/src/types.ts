export type Theme = 'dark' | 'light'

export type WorkspaceStatus = 'backlog' | 'in_progress' | 'review' | 'done'

/** Estado do agente da sessão ativa; o que a sidebar e o Overview mostram. */
export type AgentState = 'idle' | 'running' | 'waiting' | 'failed'

/** Estado de vida do workspace (worktree). */
export type WorkspaceLife = 'creating' | 'ready' | 'failed'

export type PermissionMode = 'ask' | 'plan' | 'accept-edits'

export type Repository = {
  id: string
  name: string
}

export type CheckRun = {
  name: string
  state: 'passing' | 'failing' | 'pending'
  /** Check opcional: falhar não bloqueia o merge. */
  optional?: boolean
}

export type PrCommit = { sha: string; message: string; ago: string }

export type PullRequest = {
  number: number
  state: 'open' | 'merged'
  title: string
  /** Markdown simples: `## título`, `- item` e parágrafos. */
  description: string
  reviewers: string[]
  runs: CheckRun[]
  commits: PrCommit[]
}

export type Workspace = {
  id: string
  name: string
  repoId: string
  branch: string
  base: string
  status: WorkspaceStatus
  life: WorkspaceLife
  /** Passos da criação, preenchidos enquanto `life === 'creating'`. */
  setup?: { steps: string[]; done: number; error?: string }
  pr?: PullRequest
  sessionIds: string[]
}

export type ChatEvent =
  | { id: string; kind: 'user'; at: string; text: string }
  | { id: string; kind: 'assistant'; at: string; text: string; streaming?: boolean }
  | {
      id: string
      kind: 'tool'
      at: string
      name: string
      summary: string
      status: 'running' | 'done' | 'error' | 'denied'
      output?: string
    }
  | {
      id: string
      kind: 'permission'
      at: string
      tool: string
      command: string
      /** Regra sugerida pelo agente ("sempre permitir…"), vinda de `permission_suggestions`. */
      suggestion?: string
      status: 'pending' | 'allowed' | 'denied'
      /** O usuário escolheu a regra sugerida em vez de permitir só esta vez. */
      always?: boolean
    }

export type Session = {
  id: string
  workspaceId: string
  title: string
  state: AgentState
  model: string
  permissionMode: PermissionMode
  /** Custo acumulado da sessão, em USD. */
  costUsd: number
  events: ChatEvent[]
}

export type DiffLine = {
  kind: 'ctx' | 'add' | 'del'
  /** Número da linha no arquivo antigo / novo. */
  oldNo?: number
  newNo?: number
  text: string
}

export type DiffHunk = { header: string; lines: DiffLine[] }

export type DiffFile = {
  path: string
  status: 'M' | 'A'
  hunks: DiffHunk[]
}

export type DiffComment = {
  id: string
  workspaceId: string
  path: string
  /** Chave da linha: `${path}:${newNo ?? oldNo}`. */
  line: number
  body: string
  sent: boolean
}

/** Segmento da faixa "Parallel runs": minutos desde 00:00. */
export type LaneSegment = { from: number; to: number; kind: 'working' | 'waiting' | 'idle' }
