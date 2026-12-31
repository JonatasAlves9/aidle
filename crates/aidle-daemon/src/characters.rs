// SPDX-License-Identifier: AGPL-3.0-or-later

//! Personagens do mascote: os embutidos (só leitura) e os do usuário, um arquivo por
//! personagem em `<data_dir>/characters/<id>.json`, mais o ativo em `characters/active`.
//!
//! O ativo mora num arquivo, e não no banco, por ser um valor só; se ele apontar para um
//! personagem que não existe mais, vale o padrão.

pub mod format;
pub mod preview;

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::bus::ServerEvent;
use crate::core::Core;
use crate::error::{CoreError, Result};
use crate::files::{ExportedDto, downloads_dir, save_new};

use format::{CharacterDocument, MAX_BYTES, check_id, parse};

/// Os embutidos: `(id, documento)`. O primeiro é o padrão.
pub const BUILTINS: [(&str, &str); 2] = [
    (
        "goatee",
        include_str!("../assets/characters/goatee.character.json"),
    ),
    (
        "curly",
        include_str!("../assets/characters/curly.character.json"),
    ),
];
const DEFAULT_ID: &str = BUILTINS[0].0;
const DIR: &str = "characters";
/// Sem extensão: nunca colide com um `<id>.json`.
const ACTIVE_FILE: &str = "active";

#[derive(Debug, Clone)]
pub struct CharacterSummary {
    pub id: String,
    pub name: String,
    pub size: [u32; 2],
    pub builtin: bool,
    pub active: bool,
}

fn builtin(id: &str) -> Option<&'static str> {
    BUILTINS.iter().find(|(b, _)| *b == id).map(|(_, s)| *s)
}

fn not_found(id: &str) -> CoreError {
    CoreError::NotFound(format!("character not found: {id:?}"))
}

fn io(e: std::io::Error) -> CoreError {
    CoreError::Internal(format!("characters: {e}"))
}

/// Só ids válidos viram caminho: nada de `..` nem separadores.
fn path_of(dir: &Path, id: &str) -> Option<PathBuf> {
    check_id(id).ok()?;
    Some(dir.join(format!("{id}.json")))
}

/// O documento de um personagem do usuário. Um arquivo que não passa no validador (editado à
/// mão, por exemplo) é como se não existisse.
fn read_user(dir: &Path, id: &str) -> Option<(CharacterDocument, String)> {
    let file = std::fs::File::open(path_of(dir, id)?).ok()?;
    let mut bytes = Vec::new();
    // um byte a mais que o limite basta para o validador recusar
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    match parse(&bytes) {
        Ok(doc) if doc.id == id => Some((doc, String::from_utf8(bytes).ok()?)),
        Ok(_) => {
            tracing::warn!("personagem {id}: o id do arquivo é outro");
            None
        }
        Err(e) => {
            tracing::warn!("personagem {id} ignorado: {e}");
            None
        }
    }
}

fn source(dir: &Path, id: &str) -> Option<String> {
    match builtin(id) {
        Some(s) => Some(s.to_string()),
        None => read_user(dir, id).map(|(_, s)| s),
    }
}

fn active_id(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(ACTIVE_FILE))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|id| source(dir, id).is_some())
        .unwrap_or_else(|| DEFAULT_ID.into())
}

/// Grava num temporário e renomeia: quem lê vê o arquivo antigo ou o novo, nunca um pedaço.
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    let done = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, dir.join(name)));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

fn summaries(dir: &Path) -> Result<Vec<CharacterSummary>> {
    let active = active_id(dir);
    let summary = |doc: CharacterDocument, builtin: bool| CharacterSummary {
        active: doc.id == active,
        id: doc.id,
        name: doc.name,
        size: doc.size,
        builtin,
    };
    let mut out = Vec::new();
    for (id, text) in BUILTINS {
        let doc = parse(text.as_bytes())
            .map_err(|e| CoreError::Internal(format!("built-in character {id}: {e}")))?;
        out.push(summary(doc, true));
    }
    let mut mine = Vec::new();
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let name = entry.map_err(io)?.file_name();
                let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".json")) else {
                    continue;
                };
                if builtin(id).is_none()
                    && let Some((doc, _)) = read_user(dir, id)
                {
                    mine.push(summary(doc, false));
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io(e)),
    }
    mine.sort_by_cached_key(|c| (c.name.to_lowercase(), c.id.clone()));
    out.append(&mut mine);
    Ok(out)
}

/// Copia o documento para `dest`, sem sobrescrever o que já existe lá.
fn export_to(dir: &Path, id: &str, dest: &Path) -> Result<ExportedDto> {
    let text = source(dir, id).ok_or_else(|| not_found(id))?;
    save_new(dest, &format!("{id}.character.json"), &mut text.as_bytes())
}

impl Core {
    /// Roda uma operação nos arquivos fora das threads async.
    async fn characters_fs<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Path) -> Result<T> + Send + 'static,
    {
        let dir = self.config.data_dir.join(DIR);
        tokio::task::spawn_blocking(move || f(&dir))
            .await
            .map_err(|e| CoreError::Internal(e.to_string()))?
    }

    /// Embutidos primeiro, depois os do usuário em ordem de nome.
    pub async fn list_characters(&self) -> Result<Vec<CharacterSummary>> {
        self.characters_fs(summaries).await
    }

    /// O documento inteiro, como foi gravado.
    pub async fn get_character(&self, id: &str) -> Result<String> {
        let id = id.to_string();
        self.characters_fs(move |dir| source(dir, &id).ok_or_else(|| not_found(&id)))
            .await
    }

    /// Grava o documento na pasta Downloads.
    pub async fn export_character(&self, id: &str) -> Result<ExportedDto> {
        let id = id.to_string();
        let dest = downloads_dir()?;
        self.characters_fs(move |dir| export_to(dir, &id, &dest))
            .await
    }

    pub async fn active_character(&self) -> Result<String> {
        self.characters_fs(|dir| {
            let id = active_id(dir);
            source(dir, &id).ok_or_else(|| not_found(&id))
        })
        .await
    }

    pub async fn set_active_character(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.characters_fs(move |dir| {
            if source(dir, &id).is_none() {
                return Err(not_found(&id));
            }
            write_atomic(dir, ACTIVE_FILE, id.as_bytes()).map_err(io)
        })
        .await?;
        self.bus.publish(ServerEvent::CharactersChanged);
        Ok(())
    }

    /// Cria ou substitui um personagem do usuário. Devolve `true` se ele não existia.
    pub async fn save_character(&self, id: &str, bytes: Vec<u8>) -> Result<bool> {
        let id = id.to_string();
        let created = self
            .characters_fs(move |dir| {
                check_id(&id).map_err(CoreError::Invalid)?;
                if builtin(&id).is_some() {
                    return Err(CoreError::Conflict(format!(
                        "{id:?} is a built-in character; use another id"
                    )));
                }
                let doc = parse(&bytes).map_err(CoreError::Invalid)?;
                if doc.id != id {
                    return Err(CoreError::Invalid(format!(
                        "\"id\" is {:?} but the address says {id:?}",
                        doc.id
                    )));
                }
                let name = format!("{id}.json");
                let created = !dir.join(&name).exists();
                write_atomic(dir, &name, &bytes).map_err(io)?;
                Ok(created)
            })
            .await?;
        self.bus.publish(ServerEvent::CharactersChanged);
        Ok(created)
    }

    pub async fn delete_character(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.characters_fs(move |dir| {
            if builtin(&id).is_some() {
                return Err(CoreError::Conflict(format!(
                    "{id:?} is a built-in character and cannot be deleted"
                )));
            }
            let path = path_of(dir, &id).ok_or_else(|| not_found(&id))?;
            let was_active = active_id(dir) == id;
            std::fs::remove_file(path).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => not_found(&id),
                _ => io(e),
            })?;
            // para um personagem novo com o mesmo id não voltar ativo sozinho
            if was_active {
                let _ = std::fs::remove_file(dir.join(ACTIVE_FILE));
            }
            Ok(())
        })
        .await?;
        self.bus.publish(ServerEvent::CharactersChanged);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exporta_sem_sobrescrever() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, dest) = (tmp.path().join("characters"), tmp.path().join("Downloads"));
        let first = export_to(&dir, "curly", &dest).unwrap();
        assert!(first.saved_to.ends_with("curly.character.json"));
        let second = export_to(&dir, "curly", &dest).unwrap();
        assert!(second.saved_to.ends_with("curly.character (1).json"));
        assert_eq!(
            std::fs::read_to_string(second.saved_to).unwrap(),
            BUILTINS[1].1
        );
        assert!(export_to(&dir, "../x", &dest).is_err());
    }

    #[test]
    fn a_troca_atomica_nao_deixa_temporarios() {
        let tmp = tempfile::tempdir().unwrap();
        write_atomic(tmp.path(), "a.json", b"um").unwrap();
        write_atomic(tmp.path(), "a.json", b"dois").unwrap();
        let names: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["a.json"]);
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("a.json")).unwrap(),
            "dois"
        );
    }
}
