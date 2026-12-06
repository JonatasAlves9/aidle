// Dados falsos do protótipo. Tudo que aparece duas vezes na UI (totais, contagens, custos)
// é calculado a partir destas linhas, nunca digitado à parte.
import type {
  DiffFile,
  DiffHunk,
  DiffLine,
  LaneSegment,
  Repository,
  Session,
  Workspace,
} from '../types'

export const hhmm = (min: number): string =>
  `${String(Math.floor(min / 60)).padStart(2, '0')}:${String(min % 60).padStart(2, '0')}`
export const minutes = (t: string): number => {
  const [h, m] = t.split(':').map(Number)
  return h * 60 + m
}

/** Relógio fixo do protótipo: o "agora" de todos os dados. */
export const NOW = minutes('14:32')
/** Janela da faixa "Parallel runs". */
export const WINDOW_START = minutes('13:45')

export const repos: Repository[] = [
  { id: 'aidle', name: 'aidle' },
  { id: 'billing', name: 'billing-service' },
  { id: 'site', name: 'marketing-site' },
]

// ── Diffs ───────────────────────────────────────────────────────────────────────────
/** Monta um hunk a partir de linhas prefixadas com ' ', '+' ou '-', numerando-as. */
function hunk(oldStart: number, newStart: number, src: string): DiffHunk {
  let o = oldStart
  let n = newStart
  const lines: DiffLine[] = src
    .split('\n')
    .filter((l) => l.length > 0)
    .map((l) => {
      const p = l[0]
      const text = l.slice(1)
      if (p === '+') return { kind: 'add', newNo: n++, text }
      if (p === '-') return { kind: 'del', oldNo: o++, text }
      return { kind: 'ctx', oldNo: o++, newNo: n++, text }
    })
  const oldCount = lines.filter((l) => l.kind !== 'add').length
  const newCount = lines.filter((l) => l.kind !== 'del').length
  return { header: `@@ -${oldStart},${oldCount} +${newStart},${newCount} @@`, lines }
}

const lisbonDiff: DiffFile[] = [
  {
    path: 'crates/aidle-daemon/src/lib.rs',
    status: 'M',
    hunks: [
      hunk(
        7,
        7,
        ` use axum::{Json, Router, routing::get};
 use serde::Serialize;
+
+pub mod worktree;

 #[derive(Debug, Serialize, PartialEq, Eq)]
 pub struct Health {`,
      ),
    ],
  },
  {
    path: 'crates/aidle-daemon/src/worktree.rs',
    status: 'A',
    hunks: [
      hunk(
        0,
        1,
        `+use std::path::{Path, PathBuf};
+use std::process::Command;
+
+use anyhow::{Context, Result, bail};
+
+/// Cria um worktree em \`dir\` com uma branch nova a partir de \`base\`.
+pub fn add(repo: &Path, dir: &Path, branch: &str, base: &str) -> Result<PathBuf> {
+    let out = Command::new("git")
+        .current_dir(repo)
+        .args(["worktree", "add", "-b", branch])
+        .arg(dir)
+        .arg(base)
+        .output()
+        .context("falha ao executar git")?;
+    if !out.status.success() {
+        bail!("git worktree add: {}", String::from_utf8_lossy(&out.stderr).trim());
+    }
+    Ok(dir.to_path_buf())
+}
+
+/// Remove o worktree, mesmo com alterações não commitadas.
+pub fn remove(repo: &Path, dir: &Path) -> Result<()> {
+    let out = Command::new("git")
+        .current_dir(repo)
+        .args(["worktree", "remove", "--force"])
+        .arg(dir)
+        .output()
+        .context("falha ao executar git")?;
+    if !out.status.success() {
+        bail!("git worktree remove: {}", String::from_utf8_lossy(&out.stderr).trim());
+    }
+    Ok(())
+}`,
      ),
    ],
  },
  {
    path: 'crates/aidle-daemon/tests/worktree.rs',
    status: 'A',
    hunks: [
      hunk(
        0,
        1,
        `+use std::process::Command;
+
+#[test]
+fn cria_e_remove_worktree() {
+    let tmp = std::env::temp_dir().join("aidle-wt-test");
+    let _ = std::fs::remove_dir_all(&tmp);
+    let repo = tmp.join("repo");
+    std::fs::create_dir_all(&repo).unwrap();
+    Command::new("git").current_dir(&repo).args(["init", "-q", "-b", "main"]).status().unwrap();
+
+    let dir = tmp.join("wt");
+    aidle_daemon::worktree::add(&repo, &dir, "feat/x", "main").unwrap();
+    assert!(dir.join(".git").exists());
+
+    aidle_daemon::worktree::remove(&repo, &dir).unwrap();
+    assert!(!dir.exists());
+}`,
      ),
    ],
  },
]

const osakaDiff: DiffFile[] = [
  {
    path: 'crates/aidle-daemon/src/store/migrations/0001_init.sql',
    status: 'A',
    hunks: [
      hunk(
        0,
        1,
        `+CREATE TABLE repositories (
+  id             TEXT PRIMARY KEY,
+  name           TEXT NOT NULL,
+  path           TEXT NOT NULL UNIQUE,
+  default_branch TEXT NOT NULL DEFAULT 'main',
+  created_at     INTEGER NOT NULL
+);
+
+CREATE TABLE workspaces (
+  id            TEXT PRIMARY KEY,
+  repository_id TEXT NOT NULL REFERENCES repositories(id),
+  name          TEXT NOT NULL,
+  branch        TEXT NOT NULL,
+  state         TEXT NOT NULL DEFAULT 'creating',
+  created_at    INTEGER NOT NULL
+);`,
      ),
    ],
  },
]

const denverDiff: DiffFile[] = [
  {
    path: 'src/invoice/total.ts',
    status: 'M',
    hunks: [
      hunk(
        11,
        11,
        ` export function invoiceTotal(lines: Line[]): number {
-  const sum = lines.reduce((acc, l) => acc + l.unitPrice * l.qty, 0)
-  return Math.round(sum * 100) / 100
+  // Somamos em centavos inteiros para não acumular erro de ponto flutuante.
+  const cents = lines.reduce((acc, l) => acc + Math.round(l.unitPrice * 100) * l.qty, 0)
+  return cents / 100
 }`,
      ),
    ],
  },
]

const recifeDiff: DiffFile[] = [
  {
    path: '.github/workflows/ci.yml',
    status: 'M',
    hunks: [
      hunk(
        22,
        22,
        `     strategy:
       fail-fast: false
       matrix:
-        os: [ubuntu-latest, macos-latest]
+        os: [ubuntu-latest, macos-latest, windows-latest]
     steps:
       - uses: actions/checkout@v4`,
      ),
    ],
  },
]

const zagrebDiff: DiffFile[] = [
  {
    path: 'src/refunds/handler.ts',
    status: 'A',
    hunks: [
      hunk(
        0,
        1,
        `+import { refund } from './service'
+
+export async function postRefund(req: Request): Promise<Response> {
+  const { invoiceId, amountCents } = await req.json()
+  if (!Number.isInteger(amountCents) || amountCents <= 0) {
+    return Response.json({ error: 'amountCents must be a positive integer' }, { status: 422 })
+  }
+  const result = await refund(invoiceId, amountCents)
+  return Response.json(result, { status: 201 })
+}`,
      ),
    ],
  },
]

export const diffs: Record<string, DiffFile[]> = {
  zagreb: zagrebDiff,
  lisbon: lisbonDiff,
  osaka: osakaDiff,
  denver: denverDiff,
  recife: recifeDiff,
}

export const fileStats = (f: DiffFile) => {
  const lines = f.hunks.flatMap((h) => h.lines)
  return {
    add: lines.filter((l) => l.kind === 'add').length,
    del: lines.filter((l) => l.kind === 'del').length,
  }
}

// ── Workspaces ──────────────────────────────────────────────────────────────────────
export const initialWorkspaces: Workspace[] = [
  {
    id: 'lisbon',
    name: 'lisbon',
    repoId: 'aidle',
    branch: 'feat/worktree-manager',
    base: 'main',
    status: 'in_progress',
    life: 'ready',
    sessionIds: ['lisbon-1', 'lisbon-2'],
  },
  {
    id: 'osaka',
    name: 'osaka',
    repoId: 'aidle',
    branch: 'feat/sqlite-store',
    base: 'main',
    status: 'in_progress',
    life: 'ready',
    sessionIds: ['osaka-1'],
  },
  {
    id: 'recife',
    name: 'recife',
    repoId: 'aidle',
    branch: 'chore/ci-windows',
    base: 'main',
    status: 'in_progress',
    life: 'ready',
    sessionIds: ['recife-1'],
  },
  {
    id: 'tunis',
    name: 'tunis',
    repoId: 'site',
    branch: 'feat/og-images',
    base: 'main',
    status: 'in_progress',
    life: 'ready',
    sessionIds: ['tunis-1'],
  },
  {
    id: 'tallinn',
    name: 'tallinn',
    repoId: 'site',
    branch: 'feat/pricing-page',
    base: 'main',
    status: 'in_progress',
    life: 'failed',
    setup: {
      steps: ['Create worktree', 'Copy .env files', 'Run setup script'],
      done: 2,
      error: 'pnpm install exited with code 1: registry returned 404 for @marketing/design-tokens@2.3.0',
    },
    sessionIds: [],
  },
  {
    id: 'denver',
    name: 'denver',
    repoId: 'billing',
    branch: 'fix/invoice-rounding',
    base: 'main',
    status: 'review',
    life: 'ready',
    pr: {
      number: 48,
      state: 'open',
      title: 'Fix invoice rounding on multi-currency totals',
      description:
        '## What\n- Round each line item before summing, so totals match the sum of the printed lines\n- Add rounding cases for JPY (no decimals) and KWD (three decimals)\n\n## Notes\nThe old code rounded once at the end, which drifted by one cent on large invoices.',
      reviewers: [],
      runs: [
        { name: 'Test', state: 'passing' },
        { name: 'Lint', state: 'passing' },
        { name: 'Build', state: 'passing' },
        { name: 'Windows build', state: 'failing', optional: true },
      ],
      commits: [
        { sha: '7ac41e2', message: 'fix(invoice): round per line item before summing', ago: '3h ago' },
        { sha: '19d0b6f', message: 'test(invoice): add JPY and KWD rounding cases', ago: '2h ago' },
      ],
    },
    sessionIds: ['denver-1'],
  },
  {
    id: 'zagreb',
    name: 'zagreb',
    repoId: 'billing',
    branch: 'feat/refund-endpoint',
    base: 'main',
    status: 'review',
    life: 'ready',
    pr: {
      number: 49,
      state: 'open',
      title: 'Add refund endpoint',
      description:
        '## What\n- POST /refunds with idempotency key\n- Partial refunds up to the captured amount\n\n## Not done\nWebhook for refund.failed is still missing.',
      reviewers: ['mara'],
      runs: [
        { name: 'Test', state: 'failing' },
        { name: 'Lint', state: 'passing' },
        { name: 'Build', state: 'pending' },
      ],
      commits: [
        { sha: 'c8e5a03', message: 'feat(refunds): add POST /refunds', ago: '5h ago' },
        { sha: '2f4b9d1', message: 'feat(refunds): support partial refunds', ago: '4h ago' },
        { sha: 'e60a7c8', message: 'test(refunds): idempotency key replay', ago: '4h ago' },
      ],
    },
    sessionIds: ['zagreb-1'],
  },
  {
    id: 'kyoto',
    name: 'kyoto',
    repoId: 'billing',
    branch: 'feat/export-csv',
    base: 'main',
    status: 'backlog',
    life: 'ready',
    sessionIds: [],
  },
  {
    id: 'bergen',
    name: 'bergen',
    repoId: 'site',
    branch: 'fix/sitemap-lastmod',
    base: 'main',
    status: 'done',
    life: 'ready',
    pr: {
      number: 45,
      state: 'merged',
      title: 'Fix lastmod in sitemap.xml',
      description: '## What\n- Use the page\'s updated date instead of the build date for `lastmod`',
      reviewers: ['sam'],
      runs: [
        { name: 'Test', state: 'passing' },
        { name: 'Build', state: 'passing' },
      ],
      commits: [{ sha: 'a13d77e', message: 'fix(sitemap): use updated date for lastmod', ago: 'yesterday' }],
    },
    sessionIds: ['bergen-1'],
  },
]

// ── Sessões ─────────────────────────────────────────────────────────────────────────
const lisbonStats = diffs.lisbon.map(fileStats)
const lisbonFiles = diffs.lisbon

export const initialSessions: Session[] = [
  {
    id: 'lisbon-1',
    workspaceId: 'lisbon',
    title: 'Worktree manager',
    state: 'waiting',
    model: 'Sonnet 5.5',
    permissionMode: 'ask',
    costUsd: 1.62,
    events: [
      {
        id: 'l1-1',
        kind: 'user',
        at: '13:48',
        text: 'Implement the worktree manager from docs/architecture.md: create and remove one worktree per workspace. Add tests.',
      },
      {
        id: 'l1-2',
        kind: 'assistant',
        at: '13:48',
        text: "I'll read the architecture notes and the existing daemon crate first, then add a `worktree` module with tests.",
      },
      {
        id: 'l1-3',
        kind: 'tool',
        at: '13:49',
        name: 'Read',
        summary: 'docs/architecture.md',
        status: 'done',
        output: '214 lines',
      },
      {
        id: 'l1-4',
        kind: 'tool',
        at: '13:49',
        name: 'Read',
        summary: 'crates/aidle-daemon/src/lib.rs',
        status: 'done',
        output: '31 lines',
      },
      {
        id: 'l1-5',
        kind: 'assistant',
        at: '13:52',
        text: 'Plan: a `worktree` module that shells out to `git`, because libgit2 handles worktrees poorly, plus an integration test against a temporary repository.',
      },
      ...lisbonFiles.map((f, i) => ({
        id: `l1-e${i}`,
        kind: 'tool' as const,
        at: ['13:58', '14:03', '14:09'][i] ?? '14:09',
        name: f.status === 'A' ? 'Write' : 'Edit',
        summary: f.path,
        status: 'done' as const,
        output: f.status === 'A' ? `${lisbonStats[i].add} lines` : `+${lisbonStats[i].add} −${lisbonStats[i].del}`,
      })),
      {
        id: 'l1-6',
        kind: 'assistant',
        at: '14:12',
        text: 'The module and its test are written. I want to run the new test against a temporary repository to confirm worktrees are created and removed.',
      },
      {
        id: 'l1-perm',
        kind: 'permission',
        at: '14:12',
        tool: 'Bash',
        command: 'cargo test -p aidle-daemon worktree::',
        suggestion: 'Always allow `cargo test`',
        status: 'pending',
      },
    ],
  },
  {
    id: 'lisbon-2',
    workspaceId: 'lisbon',
    title: 'Error type notes',
    state: 'idle',
    model: 'Haiku 5.5',
    permissionMode: 'plan',
    costUsd: 0.18,
    events: [
      {
        id: 'l2-1',
        kind: 'user',
        at: '13:40',
        text: 'Should worktree errors be a typed enum or stay as anyhow for now?',
      },
      {
        id: 'l2-2',
        kind: 'assistant',
        at: '13:41',
        text: 'Stay with `anyhow` until the API has callers that need to branch on the cause. A typed `WorktreeError` becomes worth it when the UI must tell "branch exists" from "dirty tree" apart.',
      },
    ],
  },
  {
    id: 'osaka-1',
    workspaceId: 'osaka',
    title: 'SQLite store',
    state: 'running',
    model: 'Sonnet 5.5',
    permissionMode: 'accept-edits',
    costUsd: 1.04,
    events: [
      {
        id: 'o1-1',
        kind: 'user',
        at: '13:45',
        text: 'Add the SQLite store from docs/domain-model.md with versioned migrations. Start with repositories and workspaces.',
      },
      {
        id: 'o1-2',
        kind: 'assistant',
        at: '13:46',
        text: 'Starting with `rusqlite` and a migrations table, so each file in `migrations/` runs once and in order.',
      },
      {
        id: 'o1-3',
        kind: 'tool',
        at: '14:09',
        name: 'Write',
        summary: 'crates/aidle-daemon/src/store/migrations/0001_init.sql',
        status: 'done',
        output: `${fileStats(osakaDiff[0]).add} lines`,
      },
      {
        id: 'o1-4',
        kind: 'tool',
        at: '14:31',
        name: 'Edit',
        summary: 'crates/aidle-daemon/src/store/mod.rs',
        status: 'running',
      },
    ],
  },
  {
    id: 'recife-1',
    workspaceId: 'recife',
    title: 'Windows in CI',
    state: 'waiting',
    model: 'Sonnet 5.5',
    permissionMode: 'ask',
    costUsd: 0.57,
    events: [
      {
        id: 'r1-1',
        kind: 'user',
        at: '14:00',
        text: 'Add windows-latest to the Rust matrix in CI and make sure clippy still passes.',
      },
      {
        id: 'r1-2',
        kind: 'tool',
        at: '14:08',
        name: 'Edit',
        summary: '.github/workflows/ci.yml',
        status: 'done',
        output: '+1 −1',
      },
      {
        id: 'r1-3',
        kind: 'assistant',
        at: '14:21',
        text: 'The matrix now includes Windows. I want to confirm clippy is still clean with warnings denied.',
      },
      {
        id: 'r1-perm',
        kind: 'permission',
        at: '14:21',
        tool: 'Bash',
        command: 'cargo clippy --workspace --all-targets -- -D warnings',
        suggestion: 'Always allow `cargo clippy`',
        status: 'pending',
      },
    ],
  },
  {
    id: 'tunis-1',
    workspaceId: 'tunis',
    title: 'Open Graph images',
    state: 'running',
    model: 'Opus 5.5',
    permissionMode: 'accept-edits',
    costUsd: 0.33,
    events: [
      {
        id: 't1-1',
        kind: 'user',
        at: '14:15',
        text: 'Generate Open Graph images for every blog post at build time.',
      },
      {
        id: 't1-2',
        kind: 'assistant',
        at: '14:16',
        text: 'Checking how the blog routes are generated before choosing where the image step belongs.',
      },
      {
        id: 't1-3',
        kind: 'tool',
        at: '14:31',
        name: 'Bash',
        summary: 'pnpm build',
        status: 'running',
      },
    ],
  },
  {
    id: 'denver-1',
    workspaceId: 'denver',
    title: 'Invoice rounding',
    state: 'idle',
    model: 'Sonnet 5.5',
    permissionMode: 'ask',
    costUsd: 0.71,
    events: [
      {
        id: 'd1-1',
        kind: 'user',
        at: '13:46',
        text: 'Invoice totals are off by a cent for some carts. Find out why and fix it.',
      },
      {
        id: 'd1-2',
        kind: 'assistant',
        at: '13:52',
        text: 'The total sums floating-point prices and rounds once at the end, so 0.1 + 0.2 style errors survive. I will sum integer cents instead.',
      },
      {
        id: 'd1-3',
        kind: 'tool',
        at: '13:55',
        name: 'Edit',
        summary: 'src/invoice/total.ts',
        status: 'done',
        output: `+${fileStats(denverDiff[0]).add} −${fileStats(denverDiff[0]).del}`,
      },
      {
        id: 'd1-4',
        kind: 'tool',
        at: '13:58',
        name: 'Bash',
        summary: 'pnpm test',
        status: 'done',
        output: '42 passed, 0 failed',
      },
      {
        id: 'd1-5',
        kind: 'assistant',
        at: '13:58',
        text: 'Fixed. Totals are now summed in integer cents. The 42 existing tests pass, and I added a regression case for the cart that was one cent off.',
      },
    ],
  },
  {
    id: 'zagreb-1',
    workspaceId: 'zagreb',
    title: 'Refund endpoint',
    state: 'idle',
    model: 'Opus 5.5',
    permissionMode: 'ask',
    costUsd: 0.41,
    events: [
      {
        id: 'z1-1',
        kind: 'user',
        at: '13:20',
        text: 'Add POST /refunds that validates the amount and calls the refund service.',
      },
      {
        id: 'z1-2',
        kind: 'tool',
        at: '13:31',
        name: 'Write',
        summary: 'src/refunds/handler.ts',
        status: 'done',
        output: `${fileStats(zagrebDiff[0]).add} lines`,
      },
      {
        id: 'z1-3',
        kind: 'assistant',
        at: '13:33',
        text: 'The endpoint is in place and rejects non-integer or non-positive amounts with a 422. CI is failing on the contract test, which still expects the old response shape.',
      },
    ],
  },
  {
    id: 'bergen-1',
    workspaceId: 'bergen',
    title: 'Sitemap lastmod',
    state: 'idle',
    model: 'Haiku 5.5',
    permissionMode: 'ask',
    costUsd: 0.19,
    events: [
      { id: 'b1-1', kind: 'user', at: '13:30', text: 'The sitemap lists every page as modified today. Use the real date from git.' },
      { id: 'b1-2', kind: 'assistant', at: '13:34', text: 'Done. `lastmod` now comes from the last commit that touched each page.' },
    ],
  },
]

// ── Faixa "Parallel runs" ───────────────────────────────────────────────────────────
const seg = (a: string, b: string, kind: LaneSegment['kind']): LaneSegment => ({
  from: minutes(a),
  to: minutes(b),
  kind,
})

export const lanes: Record<string, LaneSegment[]> = {
  lisbon: [seg('13:48', '14:12', 'working'), seg('14:12', '14:32', 'waiting')],
  osaka: [seg('13:45', '14:06', 'working'), seg('14:06', '14:09', 'idle'), seg('14:09', '14:32', 'working')],
  recife: [seg('14:00', '14:21', 'working'), seg('14:21', '14:32', 'waiting')],
  tunis: [seg('14:15', '14:32', 'working')],
  denver: [seg('13:46', '13:58', 'working'), seg('13:58', '14:32', 'idle')],
}

/** Quando o agente passou a esperar o usuário, em minutos, para "waiting 20 min". */
export const waitingSince = (workspaceId: string): number | undefined =>
  lanes[workspaceId]?.find((s) => s.kind === 'waiting')?.from

// ── Verificações de consistência (aparecem no console em desenvolvimento) ────────────
const costToday = Math.round(initialSessions.reduce((s, x) => s + x.costUsd, 0) * 100) / 100
console.assert(costToday === 5.05, 'custo do dia deveria somar 5.05, deu', costToday)
for (const [id, segs] of Object.entries(lanes)) {
  segs.forEach((s, i) => {
    console.assert(s.from < s.to, `lane ${id}: segmento ${i} invertido`)
    console.assert(s.from >= WINDOW_START && s.to <= NOW, `lane ${id}: fora da janela`)
    if (i > 0) console.assert(segs[i - 1].to === s.from, `lane ${id}: buraco entre segmentos`)
  })
}
console.assert(lisbonStats.every((s) => s.add + s.del > 0), 'diff vazio no lisbon')

// ── Painel direito: artifacts, árvore de arquivos e scripts do repositório ───────────
export type Artifact = {
  id: string
  name: string
  kind: 'html' | 'md' | 'png'
  /** Texto do preview (só para md). */
  body?: string
}

/** Arquivos que o agente deixou em `.context/` do workspace. */
export const artifacts: Record<string, Artifact[]> = {
  lisbon: [
    {
      id: 'a1',
      name: 'worktree-lifecycle.html',
      kind: 'html',
    },
    {
      id: 'a2',
      name: 'git-worktree-notes.md',
      kind: 'md',
      body: '# git worktree: notas\n\n- `git worktree add -b <branch> <dir> <base>` cria o diretório e a branch de uma vez.\n- `git worktree remove --force` apaga mesmo com alterações não commitadas.\n- Duas chamadas ao mesmo repositório ao mesmo tempo disputam o lock do `.git`: serializar por caminho de repositório.\n- Em Windows, caminhos longos exigem `core.longpaths=true`.',
    },
    { id: 'a3', name: 'add-remove-timing.png', kind: 'png' },
  ],
  osaka: [
    {
      id: 'a4',
      name: 'migrations-plan.md',
      kind: 'md',
      body: '# Plano de migrações\n\n1. `0001_init.sql`: repositories e workspaces.\n2. `0002_sessions.sql`: sessions e session_events (append-only).\n3. `0003_comments.sql`: diff_comments e pull_request_links.\n\nCada arquivo roda uma vez, em ordem, dentro de uma transação.',
    },
  ],
  denver: [{ id: 'a5', name: 'rounding-cases.md', kind: 'md', body: '# Casos de arredondamento\n\n| carrinho | antes | depois |\n|---|---|---|\n| 3 × 0,10 | 0,30000000000000004 → 0,30 | 0,30 |\n| 7 × 19,99 | 139,92999999999998 → 139,93 | 139,93 |' }],
}

/** Árvore de arquivos de cada repositório (parcial; as mudanças do diff entram por cima). */
export const repoFiles: Record<string, string[]> = {
  aidle: [
    'Cargo.toml',
    'README.md',
    'rust-toolchain.toml',
    '.github/workflows/ci.yml',
    'crates/aidle-daemon/Cargo.toml',
    'crates/aidle-daemon/src/lib.rs',
    'crates/aidle-daemon/src/main.rs',
    'crates/aidle-daemon/tests/health.rs',
    'docs/architecture.md',
    'docs/domain-model.md',
    'docs/roadmap.md',
    'ui/package.json',
    'ui/src/App.tsx',
    'ui/src/main.tsx',
  ],
  billing: [
    'package.json',
    'src/invoice/total.ts',
    'src/invoice/total.test.ts',
    'src/invoice/format.ts',
    'src/refunds/service.ts',
    'src/server.ts',
    'README.md',
  ],
  site: [
    'package.json',
    'astro.config.mjs',
    'src/pages/index.astro',
    'src/pages/blog/[slug].astro',
    'src/pages/sitemap.xml.ts',
    'src/components/Header.astro',
    'public/favicon.svg',
  ],
}

/** Scripts configurados por repositório (Setup e Run do dock). */
export const repoScripts: Record<string, { setup: string; run: string; setupLog: string[]; runLog: string[] }> = {
  aidle: {
    setup: 'cd ui && pnpm install',
    run: 'cargo run -p aidle-daemon',
    setupLog: ['Lockfile is up to date, resolution step is skipped', 'Packages: +124', 'Done in 3.1s'],
    runLog: [
      '   Compiling aidle-daemon v0.0.1',
      '    Finished `dev` profile [unoptimized + debuginfo] in 4.2s',
      '     Running `target/debug/aidle-daemon`',
      'aidle-daemon escutando em http://127.0.0.1:7433',
    ],
  },
  billing: {
    setup: 'pnpm install',
    run: 'pnpm dev',
    setupLog: ['Progress: resolved 312, reused 312, downloaded 0', 'Done in 2.4s'],
    runLog: ['> billing-service@1.4.0 dev', '> tsx watch src/server.ts', 'listening on http://localhost:4000'],
  },
  site: {
    setup: 'pnpm install',
    run: 'pnpm dev',
    setupLog: ['Progress: resolved 540, reused 538, downloaded 2', 'Done in 5.8s'],
    runLog: ['> marketing-site@2.0.0 dev', 'astro v5.1.0 started in 612ms', '  Local  http://localhost:4321/'],
  },
}

/** Checks que o CI do repositório roda num PR novo. */
export const repoChecks: Record<string, string[]> = {
  aidle: ['Rust (ubuntu-latest)', 'Rust (macos-latest)', 'Rust (windows-latest)', 'UI'],
  billing: ['Test', 'Lint', 'Build'],
  site: ['Test', 'Build'],
}
