// SPDX-License-Identifier: AGPL-3.0-or-later
// A conversa (mensagens, pedidos de permissão, streaming e campo de mensagem), sem nada do que
// cerca um workspace: quem usa decide o que vai em volta.
import { useEffect } from 'react'
import { useStore } from '../state/ctx'
import type { Session, Workspace } from '../types'
import { Transcript } from './Chat'
import { Composer } from './Composer'
import { UsageBar } from './UsageBar'

export function ChatPane({
  workspace,
  session,
  hidden,
  conductor,
}: {
  workspace: Workspace
  session: Session | undefined
  /** Escondida, não desmontada: o rascunho e a rolagem continuam. */
  hidden?: boolean
  /** O nome do conductor, quando a conversa é a dele: o campo só oferece o que ele aceita. */
  conductor?: string
}) {
  const { state, actions } = useStore()
  const sessionId = session?.id
  const { connection } = state
  // `connection` nas dependências: um histórico que falhou com o daemon fora é buscado de novo.
  useEffect(() => {
    if (sessionId) actions.loadHistory(sessionId)
  }, [sessionId, connection, actions])

  return (
    <div className="chat-body" hidden={hidden}>
      <Transcript key={sessionId ?? 'new'} session={session} workspace={workspace} conductor={conductor} />
      {state.settings.showUsage && <UsageBar workspaceId={workspace.id} session={session} />}
      <Composer key={`c-${workspace.id}`} workspaceId={workspace.id} session={session} conductor={conductor} />
    </div>
  )
}
