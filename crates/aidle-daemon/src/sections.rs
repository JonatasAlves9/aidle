// SPDX-License-Identifier: AGPL-3.0-or-later

//! Seções da sidebar: grupos de workspaces criados pelo usuário.

use aidle_store::{Section, StoreError, Workspace};

use crate::bus::ServerEvent;
use crate::core::Core;
use crate::error::{CoreError, Result};

const MAX_NAME: usize = 60;

fn clean(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(CoreError::Invalid(format!(
            "a section name needs 1 to {MAX_NAME} characters"
        )));
    }
    Ok(name.into())
}

fn taken(e: CoreError) -> CoreError {
    match e {
        CoreError::Conflict(_) => CoreError::Conflict("a section with this name exists".into()),
        other => other,
    }
}

impl Core {
    pub async fn list_sections(&self) -> Result<Vec<Section>> {
        self.db(|s| s.list_sections()).await
    }

    /// A lista inteira vai no evento: são poucas, e o cliente só substitui a dele.
    async fn publish_sections(&self) -> Result<()> {
        let list = self.list_sections().await?;
        self.bus.publish(ServerEvent::SectionsChanged(list));
        Ok(())
    }

    pub async fn create_section(&self, name: &str) -> Result<Section> {
        let name = clean(name)?;
        let section = self
            .db(move |s| s.create_section(&name))
            .await
            .map_err(taken)?;
        self.publish_sections().await?;
        Ok(section)
    }

    pub async fn rename_section(&self, id: &str, name: &str) -> Result<()> {
        let (id, name) = (id.to_string(), clean(name)?);
        self.db(move |s| s.rename_section(&id, &name))
            .await
            .map_err(taken)?;
        self.publish_sections().await
    }

    pub async fn delete_section(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.db(move |s| s.delete_section(&id)).await?;
        self.publish_sections().await
    }

    /// `None` tira o workspace da seção.
    pub async fn set_workspace_section(
        &self,
        workspace_id: &str,
        section: Option<String>,
    ) -> Result<Workspace> {
        let id = workspace_id.to_string();
        let ws = self
            .db(move |s| {
                if let Some(wanted) = &section
                    && !s.list_sections()?.iter().any(|x| &x.id == wanted)
                {
                    return Err(StoreError::NotFound {
                        entity: "section",
                        id: wanted.clone(),
                    });
                }
                s.set_workspace_section(&id, section.as_deref())
            })
            .await?;
        self.bus.publish(ServerEvent::WorkspaceUpdated(ws.clone()));
        Ok(ws)
    }
}
