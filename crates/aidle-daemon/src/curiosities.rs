// SPDX-License-Identifier: AGPL-3.0-or-later

//! Curiosidades do mascote: o "Neste dia" da Wikipedia (acontecimentos reais do dia, no idioma da
//! interface). É um GET simples, sem chave e sem enviar nada do usuário nem dos projetos. O
//! resultado fica em memória até o dia mudar, então a Wikipedia é chamada no máximo uma vez
//! por dia e idioma.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::core::Core;
use crate::error::{CoreError, Result};

/// Idiomas em que a Wikipedia publica o "Neste dia".
const LANGS: &[&str] = &["en", "pt", "es", "fr", "de", "it"];
/// Quanto esperar a Wikipedia.
const TIMEOUT: Duration = Duration::from_secs(8);
/// Quanto guardar uma falha, para não insistir a cada abertura da conversa.
const FAILURE_TTL: Duration = Duration::from_secs(10 * 60);
/// Textos maiores que isto não cabem numa caixa pequena.
const MAX_TEXT: usize = 200;
/// Quantas curiosidades guardar.
const MAX_ITEMS: usize = 60;

/// Uma curiosidade do dia.
#[derive(Debug, Clone, serde::Serialize, ts_rs::TS)]
#[ts(export)]
pub struct CuriosityDto {
    pub text: String,
    /// O ano em que aconteceu.
    pub year: Option<i32>,
}

#[derive(Default)]
pub(crate) struct Curiosities {
    cache: std::sync::Mutex<HashMap<(String, u8, u8), Entry>>,
    client: std::sync::OnceLock<reqwest::Client>,
}

struct Entry {
    at: Instant,
    items: Option<Vec<CuriosityDto>>,
}

#[derive(Deserialize, Default)]
struct Feed {
    #[serde(default)]
    events: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    text: Option<String>,
    year: Option<i32>,
}

/// Só os acontecimentos: os nascimentos são nomes com uma profissão, sem história.
fn parse(feed: Feed) -> Vec<CuriosityDto> {
    feed.events
        .into_iter()
        .filter_map(|i| {
            let text = i.text?.trim().to_string();
            if text.is_empty() || text.chars().count() > MAX_TEXT {
                return None;
            }
            Some(CuriosityDto { text, year: i.year })
        })
        .take(MAX_ITEMS)
        .collect()
}

impl Core {
    /// As curiosidades de um dia. Lista vazia quando o recurso está desligado na configuração;
    /// erro quando a Wikipedia não respondeu.
    pub async fn curiosities(&self, lang: &str, month: u8, day: u8) -> Result<Vec<CuriosityDto>> {
        if !LANGS.contains(&lang) {
            return Err(CoreError::Invalid(format!("unsupported language: {lang}")));
        }
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return Err(CoreError::Invalid(format!("invalid date: {month}/{day}")));
        }
        let Some(template) = &self.config.curiosities_url else {
            return Ok(vec![]);
        };
        let key = (lang.to_string(), month, day);
        let fresh_for = |e: &Entry| match e.items {
            Some(_) => Duration::from_secs(12 * 60 * 60),
            None => FAILURE_TTL,
        };
        if let Some(e) = self.curiosities.cache.lock().unwrap().get(&key)
            && e.at.elapsed() < fresh_for(e)
        {
            return e
                .items
                .clone()
                .ok_or_else(|| CoreError::Host("the curiosities source did not answer".into()));
        }

        let url = template
            .replace("{lang}", lang)
            .replace("{month}", &format!("{month:02}"))
            .replace("{day}", &format!("{day:02}"));
        let client = self.curiosities.client.get_or_init(|| {
            reqwest::Client::builder()
                .timeout(TIMEOUT)
                .user_agent(concat!("aidle/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("cliente HTTP")
        });
        let fetched = async {
            let feed = client
                .get(&url)
                .send()
                .await?
                .error_for_status()?
                .json::<Feed>()
                .await?;
            Ok::<_, reqwest::Error>(parse(feed))
        }
        .await;
        let items = match fetched {
            Ok(v) if !v.is_empty() => Some(v),
            Ok(_) => None,
            Err(e) => {
                tracing::warn!("curiosidades: {e}");
                None
            }
        };
        self.curiosities.cache.lock().unwrap().insert(
            key,
            Entry {
                at: Instant::now(),
                items: items.clone(),
            },
        );
        items.ok_or_else(|| CoreError::Host("the curiosities source did not answer".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(json: &str) -> Feed {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn mantem_so_o_que_tem_texto_e_cabe_na_caixa() {
        let long = "x".repeat(MAX_TEXT + 1);
        let f = feed(&format!(
            r#"{{"events":[
                {{"text":"Algo aconteceu.","year":1999}},
                {{"text":"  ","year":1}},
                {{"year":2}},
                {{"text":"{long}","year":3}}
            ],"births":[{{"text":"Alguém nasceu.","year":1950}}]}}"#
        ));
        let v = parse(f);
        assert_eq!(
            v.len(),
            1,
            "sem texto, grande demais ou nascimento ficam de fora"
        );
        assert_eq!(v[0].year, Some(1999));
    }
}
