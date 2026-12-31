// SPDX-License-Identifier: AGPL-3.0-or-later
use rusqlite::params;

use crate::{Result, Store};

/// Marca o começo e o fim de cada trecho que casou, dentro de [`SearchHit::snippet`].
pub const MATCH_START: char = '\u{1}';
pub const MATCH_END: char = '\u{2}';

const MAX_TERMS: usize = 8;
/// Palavras menores que isto só casam inteiras: `c` como prefixo acharia quase tudo.
const MIN_PREFIX: usize = 3;

/// Uma mensagem de uma conversa que casa com a busca.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub event_id: i64,
    pub session_id: String,
    pub workspace_id: String,
    pub repository_name: String,
    pub workspace_name: String,
    pub workspace_title: Option<String>,
    pub session_title: Option<String>,
    /// Escrita por você (`true`) ou pelo agente.
    pub from_user: bool,
    /// Trecho da mensagem em volta do que casou, com [`MATCH_START`] e [`MATCH_END`].
    pub snippet: String,
    pub created_at: i64,
    pub archived: bool,
}

/// Palavras comuns demais para dizer do que a conversa trata (inglês e português).
const STOPWORDS: &[&str] = &[
    "about", "after", "again", "also", "because", "before", "being", "could", "does", "doing",
    "from", "have", "here", "into", "just", "like", "make", "more", "need", "only", "other",
    "please", "should", "some", "than", "that", "their", "them", "then", "there", "these", "they",
    "this", "those", "very", "want", "what", "when", "where", "which", "while", "will", "with",
    "would", "your", "para", "como", "mais", "mas", "isso", "esse", "essa", "este", "esta", "pelo",
    "pela", "uma", "uns", "umas", "com", "sem", "por", "que", "quando", "onde", "tem", "ter",
    "fazer", "preciso", "quero", "pode", "voce", "você", "tambem", "também", "ainda", "aqui",
    "agora", "depois", "antes",
];
/// Palavras-chave que uma mensagem precisa ter para valer uma busca de memória.
const MIN_KEYWORDS: usize = 2;
const MAX_KEYWORDS: usize = 10;
const MIN_KEYWORD_LEN: usize = 4;

/// Trecho de uma conversa antiga que pode ajudar numa nova, do mesmo repositório.
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryNote {
    pub event_id: i64,
    pub session_id: String,
    pub workspace_name: String,
    pub workspace_title: Option<String>,
    pub from_user: bool,
    /// A mensagem inteira.
    pub text: String,
    pub created_at: i64,
}

/// As palavras que dizem do que a mensagem trata, como consulta FTS5 "qualquer uma delas"
/// (quem casa mais palavras sobe no ranking). `None` se houver poucas para valer a busca.
pub fn recall_query(input: &str) -> Option<String> {
    let mut seen: Vec<String> = vec![];
    for word in input.split(|c: char| !c.is_alphanumeric()) {
        let word = word.to_lowercase();
        if word.chars().count() < MIN_KEYWORD_LEN
            || word.chars().all(|c| c.is_ascii_digit())
            || STOPWORDS.contains(&word.as_str())
            || seen.contains(&word)
        {
            continue;
        }
        seen.push(word);
        if seen.len() == MAX_KEYWORDS {
            break;
        }
    }
    (seen.len() >= MIN_KEYWORDS).then(|| {
        seen.iter()
            .map(|w| format!("\"{w}\""))
            .collect::<Vec<_>>()
            .join(" OR ")
    })
}

/// Transforma o que foi digitado numa consulta FTS5 segura: cada palavra vira um termo entre
/// aspas (prefixo, se tiver ao menos [`MIN_PREFIX`] letras) e todas precisam aparecer. `None` se não sobrou nenhuma palavra.
///
/// Sem isso, `c++`, `foo-bar` ou `"` seriam erros de sintaxe do FTS5.
pub fn match_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(MAX_TERMS)
        .map(|t| match t.chars().count() >= MIN_PREFIX {
            true => format!("\"{t}\"*"),
            false => format!("\"{t}\""),
        })
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

impl Store {
    /// Mensagens de outras conversas do repositório (inclusive de workspaces já arquivados) que
    /// falam do que `text` fala, as mais próximas primeiro. A conversa `except_session` fica de fora.
    pub fn recall(
        &self,
        repository_id: &str,
        except_session: &str,
        text: &str,
        limit: usize,
    ) -> Result<Vec<MemoryNote>> {
        let Some(query) = recall_query(text) else {
            return Ok(vec![]);
        };
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT e.id, e.session_id, w.name, w.title, e.type = 'user_message', \
                    json_extract(e.payload, '$.text'), e.created_at \
             FROM message_search \
             JOIN session_events e ON e.id = message_search.rowid \
             JOIN sessions s ON s.id = e.session_id \
             JOIN workspaces w ON w.id = s.workspace_id \
             WHERE message_search MATCH ?1 AND w.repository_id = ?2 AND s.id <> ?3 \
             ORDER BY rank, e.id DESC LIMIT ?4",
        )?;
        let notes = stmt
            .query_map(
                params![query, repository_id, except_session, limit as i64],
                |r| {
                    Ok(MemoryNote {
                        event_id: r.get(0)?,
                        session_id: r.get(1)?,
                        workspace_name: r.get(2)?,
                        workspace_title: r.get(3)?,
                        from_user: r.get(4)?,
                        text: r.get(5)?,
                        created_at: r.get(6)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(notes)
    }

    /// Busca nas mensagens das conversas, das mais relevantes para as menos. Inclui as de
    /// workspaces arquivados (o histórico), mas não as de sessões excluídas.
    pub fn search_messages(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        let Some(query) = match_query(query) else {
            return Ok(vec![]);
        };
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT e.id, e.session_id, w.id, r.name, w.name, w.title, s.title, \
                    e.type = 'user_message', \
                    snippet(message_search, 0, char(1), char(2), '…', 16), \
                    e.created_at, w.state = 'archived' \
             FROM message_search \
             JOIN session_events e ON e.id = message_search.rowid \
             JOIN sessions s ON s.id = e.session_id \
             JOIN workspaces w ON w.id = s.workspace_id \
             JOIN repositories r ON r.id = w.repository_id \
             WHERE message_search MATCH ?1 AND w.kind = 'work' \
             ORDER BY rank, e.id DESC LIMIT ?2",
        )?;
        let hits = stmt
            .query_map(params![query, limit as i64], |r| {
                Ok(SearchHit {
                    event_id: r.get(0)?,
                    session_id: r.get(1)?,
                    workspace_id: r.get(2)?,
                    repository_name: r.get(3)?,
                    workspace_name: r.get(4)?,
                    workspace_title: r.get(5)?,
                    session_title: r.get(6)?,
                    from_user: r.get(7)?,
                    snippet: r.get(8)?,
                    created_at: r.get(9)?,
                    archived: r.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(hits)
    }
}
