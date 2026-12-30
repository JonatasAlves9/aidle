import type { WorkspaceDto } from './generated/WorkspaceDto'

/** O que mostrar para o workspace: o título (da primeira mensagem) ou o nome (pasta/branch). */
export function workspaceLabel(w: Pick<WorkspaceDto, 'name' | 'title'>): string {
  return w.title ?? w.name
}
