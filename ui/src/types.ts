// SPDX-License-Identifier: AGPL-3.0-or-later
// Os tipos do domínio vêm do daemon (`api/generated/`, gerados pelo `cargo test`).
import type { RepositoryDto } from './api/generated/RepositoryDto'
import type { SectionDto } from './api/generated/SectionDto'
import type { SessionDto } from './api/generated/SessionDto'
import type { SessionEventDto } from './api/generated/SessionEventDto'
import type { WorkspaceDto } from './api/generated/WorkspaceDto'

export type Repository = RepositoryDto
export type Workspace = WorkspaceDto
export type Section = SectionDto
export type Session = SessionDto
export type SessionEvent = SessionEventDto

export type Theme = 'dark' | 'light'
export type WorkspaceStatus = Workspace['status']
export type PermissionMode = Session['permissionMode']

/** Comentário numa linha do diff, guardado só até ser enviado ao agente. */
export type DiffComment = { id: string; workspaceId: string; path: string; line: number; body: string }
