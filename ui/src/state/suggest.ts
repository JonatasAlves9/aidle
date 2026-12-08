// SPDX-License-Identifier: AGPL-3.0-or-later
// O autocomplete do campo de mensagem: `/` para comandos e skills, `@` para agents e arquivos.
import type { CatalogDto } from '../api/generated/CatalogDto'

export type Trigger = { kind: '/' | '@'; from: number; query: string }

export type Suggestion = {
  group: string
  name: string
  label: string
  detail: string
  hint: string
  /** O texto que entra no lugar do que foi digitado, já com o espaço. */
  insert: string
}

const LIMIT = 50

export const optionId = (index: number) => `suggestion-${index}`

/** O Claude Code só entende um comando no começo da mensagem; `@` vale em qualquer palavra. */
export function triggerAt(text: string, caret: number): Trigger | null {
  const before = text.slice(0, caret)
  const command = /^\/([^\s/]*)$/.exec(before)
  if (command) return { kind: '/', from: 0, query: command[1] }
  const mention = /(?:^|\s)@([^\s@"]*)$/.exec(before)
  return mention ? { kind: '@', from: caret - mention[1].length - 1, query: mention[1] } : null
}

/** Troca o pedaço digitado (até o fim da palavra) pela sugestão. */
export function apply(text: string, trigger: Trigger, suggestion: Suggestion): { text: string; caret: number } {
  const start = text.slice(0, trigger.from)
  const rest = text.slice(trigger.from).replace(/^\S*[^\S\n]?/, '')
  return { text: start + suggestion.insert + rest, caret: start.length + suggestion.insert.length }
}

/** Menor é melhor; `null` não combina. */
function score(name: string, detail: string, query: string): number | null {
  if (!query) return 0
  const n = name.toLowerCase()
  if (n === query) return 0
  if (n.startsWith(query)) return 1
  // começo de um pedaço: `postman:api-testing` por `api` ou `test`
  if (n.split(/[:/_.-]/).some((part) => part.startsWith(query))) return 2
  if (n.includes(query)) return 3
  // na descrição, só com letras bastantes para não trazer a lista inteira
  return query.length > 2 && detail.toLowerCase().includes(query) ? 4 : null
}

function rank(items: Suggestion[], query: string, byDetail = false): Suggestion[] {
  const q = query.toLowerCase()
  return items
    .flatMap((item) => {
      const s = score(item.name, byDetail ? item.detail : '', q)
      return s === null ? [] : [{ item, s }]
    })
    .sort((a, b) => a.s - b.s || (q ? a.item.name.length - b.item.name.length : 0))
    .slice(0, LIMIT)
    .map((r) => r.item)
}

const oneLine = (text: string) => text.replace(/\s+/g, ' ').trim()

export function suggestionsFor(trigger: Trigger, catalog: CatalogDto | undefined, files: string[]): Suggestion[] {
  if (trigger.kind === '/') {
    const commands = (catalog?.commands ?? []).map((c) => ({
      group: 'Commands and skills',
      name: c.name,
      label: `/${c.name}`,
      detail: oneLine(c.description),
      hint: c.argumentHint,
      insert: `/${c.name} `,
    }))
    return rank(commands, trigger.query, true)
  }
  const agents = (catalog?.agents ?? []).map((a) => ({
    group: 'Agents',
    name: a.name,
    label: a.name,
    detail: oneLine(a.description),
    hint: '',
    insert: `@agent-${a.name} `,
  }))
  const paths = files.map((path) => {
    const at = path.lastIndexOf('/')
    return {
      group: 'Files',
      name: path,
      label: path.slice(at + 1),
      detail: path.slice(0, at + 1),
      hint: '',
      insert: /\s/.test(path) ? `@"${path}" ` : `@${path} `,
    }
  })
  const found = rank(paths, trigger.query)
  // o nome do arquivo conta mais que o caminho
  const q = trigger.query.toLowerCase()
  const named = (s: Suggestion) => (s.label.toLowerCase().startsWith(q) ? 0 : 1)
  // agents só pelo nome: pela descrição, passariam na frente dos arquivos
  return [...rank(agents, trigger.query), ...found.sort((a, b) => named(a) - named(b))]
}
