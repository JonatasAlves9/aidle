// SPDX-License-Identifier: AGPL-3.0-or-later

//! Núcleo do daemon do Aidle: orquestra store, git e agentes, e expõe a API local.

mod api;
mod approvals;
mod attachments;
mod bus;
mod catalog;
mod characters;
mod conductor;
mod config;
mod core;
mod curiosities;
mod editors;
mod error;
mod files;
mod guardrails;
mod mcp;
mod pr_watcher;
mod pull_requests;
mod repo_config;
mod requirements;
mod routines;
mod sections;
mod sessions;
mod task_updates;
mod terminals;
mod workspaces;

pub use aidle_agent::PermissionDecision;
pub use aidle_host::MergeMethod;
pub use api::{Health, Remote, load_or_create_token, router, router_with};
pub use attachments::AttachmentDto;
pub use bus::{Bus, ServerEvent};
pub use characters::CharacterSummary;
pub use characters::format::{CharacterAnimation, CharacterDocument};
pub use conductor::Conductor;
pub use config::Config;
pub use core::Core;
pub use editors::{EditorDto, OpenWorkspaceBody};
pub use error::{CoreError, Result};
pub use files::{ArtifactDto, ChangeDto, ExportedDto, FileContentDto, FileDiffDto};
pub use pr_watcher::PrCheckReport;
pub use pull_requests::{
    CheckDto, CommitDto, ContinueOutcome, NewPullRequestRequest, PullRequestDto,
    PullRequestStatusDto,
};
pub use repo_config::{CONFIG_FILE, RepoConfig};
pub use routines::RoutineInput;
pub use sessions::NewSessionRequest;
pub use terminals::{NewTerminalRequest, Terminal, TerminalEvent, TerminalKind};
pub use workspaces::{ArchiveOutcome, NewWorkspaceRequest, SETUP_STEPS};
