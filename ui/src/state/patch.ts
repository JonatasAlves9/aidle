// SPDX-License-Identifier: AGPL-3.0-or-later
// Lê um diff unificado de um arquivo.
export type DiffLine = { kind: 'ctx' | 'add' | 'del'; oldNo?: number; newNo?: number; text: string }
export type DiffHunk = { header: string; lines: DiffLine[] }

const HUNK = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/

export function parsePatch(patch: string): DiffHunk[] {
  const hunks: DiffHunk[] = []
  let oldNo = 0
  let newNo = 0
  for (const line of patch.split('\n')) {
    const start = HUNK.exec(line)
    if (start) {
      oldNo = Number(start[1])
      newNo = Number(start[2])
      hunks.push({ header: line, lines: [] })
      continue
    }
    const hunk = hunks.at(-1)
    // Antes do primeiro `@@` vêm os cabeçalhos do git.
    if (!hunk) continue
    const text = line.slice(1)
    if (line.startsWith('+')) hunk.lines.push({ kind: 'add', newNo: newNo++, text })
    else if (line.startsWith('-')) hunk.lines.push({ kind: 'del', oldNo: oldNo++, text })
    else if (line.startsWith(' ')) hunk.lines.push({ kind: 'ctx', oldNo: oldNo++, newNo: newNo++, text })
  }
  return hunks
}
