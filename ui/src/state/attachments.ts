// SPDX-License-Identifier: AGPL-3.0-or-later
// Como os anexos viajam dentro do texto da mensagem: os caminhos, numa lista no fim.
const MARK = '\n\nAttached files:\n'

export function withAttachments(text: string, paths: string[]): string {
  if (!paths.length) return text
  return `${text || 'See the attached files.'}${MARK}${paths.map((p) => `- ${p}`).join('\n')}`
}

/** O inverso, para o chat mostrar os arquivos pelo nome. */
export function splitAttachments(message: string): { text: string; paths: string[] } {
  const at = message.lastIndexOf(MARK)
  if (at < 0) return { text: message, paths: [] }
  const lines = message.slice(at + MARK.length).split('\n')
  if (!lines.every((l) => l.startsWith('- .context/attachments/'))) return { text: message, paths: [] }
  return { text: message.slice(0, at), paths: lines.map((l) => l.slice(2)) }
}
