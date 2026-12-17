// SPDX-License-Identifier: AGPL-3.0-or-later
import { useEffect, useState } from 'react'
import { api } from '../api/client'
import type { EditorDto } from '../api/generated/EditorDto'

/** Os editores instalados. Um daemon antigo não tem a rota: a lista fica vazia. */
export function useEditors(connection: string): EditorDto[] {
  const [editors, setEditors] = useState<EditorDto[]>([])
  useEffect(() => {
    let alive = true
    api.editors().then(
      (list) => alive && setEditors(list),
      () => {},
    )
    return () => {
      alive = false
    }
  }, [connection])
  return editors
}

export const defaultEditor = (editors: EditorDto[], chosen: string) => editors.find((e) => e.id === chosen) ?? editors[0]
