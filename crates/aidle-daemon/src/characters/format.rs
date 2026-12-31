// SPDX-License-Identifier: AGPL-3.0-or-later

//! O formato `aidle.character/1` e o seu validador.
//!
//! As mensagens de erro são lidas por quem desenha (inclusive uma IA corrigindo o próprio
//! desenho): dizem sempre o estado, o quadro, a linha e a coluna, contando a partir de 1.
//! Campos desconhecidos são recusados, para o formato poder crescer numa versão `/2`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

pub const FORMAT: &str = "aidle.character/1";
/// Tamanho máximo do arquivo inteiro.
pub const MAX_BYTES: usize = 64 * 1024;
/// Estados que um personagem pode desenhar. `idle` é obrigatório e substitui os que faltarem.
pub const STATES: [&str; 8] = [
    "idle", "thinking", "working", "waiting", "done", "error", "sleeping", "talking",
];

const MAX_ID: usize = 40;
const MAX_NAME: usize = 40;
const SIDE: std::ops::RangeInclusive<u64> = 16..=32;
const MAX_COLORS: usize = 24;
const FPS: std::ops::RangeInclusive<u64> = 1..=12;
const MAX_FRAMES: usize = 12;
/// `active` é uma rota da API; os demais são nomes de dispositivo no Windows.
const RESERVED: [&str; 23] = [
    "active", "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
    "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Um personagem, como está no arquivo.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CharacterDocument {
    pub format: String,
    pub id: String,
    pub name: String,
    /// `[largura, altura]` em pixels.
    pub size: [u32; 2],
    /// Um caractere ASCII para cada cor `#rrggbb`. `.` é transparente.
    pub palette: BTreeMap<String, String>,
    pub states: BTreeMap<String, CharacterAnimation>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CharacterAnimation {
    pub fps: u32,
    /// Sem ele, `true`.
    #[serde(rename = "loop", default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub looped: Option<bool>,
    /// Cada quadro tem uma string por linha, do tamanho da largura.
    pub frames: Vec<Vec<String>>,
}

/// `Ok` se `id` pode ser o nome de um personagem (e do arquivo dele).
pub fn check_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !ok {
        return Err(format!(
            "\"id\": {} must be 1 to {MAX_ID} characters: a-z, 0-9 and \"-\"",
            quoted(id)
        ));
    }
    if RESERVED.contains(&id) {
        return Err(format!("\"id\": {} is reserved, pick another", quoted(id)));
    }
    Ok(())
}

/// Entre aspas e curto, para não devolver um texto enorme na mensagem.
fn quoted(s: &str) -> String {
    let mut short: String = s.chars().take(MAX_NAME).collect();
    if short.len() < s.len() {
        short.push('…');
    }
    format!("{short:?}")
}

fn object<'a>(value: &'a Value, at: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{at} must be an object"))
}

fn only(map: &Map<String, Value>, known: &[&str], at: &str) -> Result<(), String> {
    match map.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(format!(
            "{at}unknown field {} (allowed: {})",
            quoted(k),
            known.join(", ")
        )),
        None => Ok(()),
    }
}

fn field<'a>(map: &'a Map<String, Value>, name: &str, at: &str) -> Result<&'a Value, String> {
    map.get(name)
        .ok_or_else(|| format!("{at}missing field \"{name}\""))
}

fn text<'a>(value: &'a Value, at: &str) -> Result<&'a str, String> {
    value
        .as_str()
        .ok_or_else(|| format!("{at} must be a string"))
}

/// Valida o arquivo inteiro e devolve o personagem.
pub fn parse(bytes: &[u8]) -> Result<CharacterDocument, String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!(
            "the file is {} bytes; the limit is {MAX_BYTES} (64 KB)",
            bytes.len()
        ));
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|e| format!("invalid JSON: {e}"))?;
    let root = object(&value, "the document")?;
    // O formato primeiro: num arquivo de outra versão, é o erro que interessa.
    let format = text(field(root, "format", "")?, "\"format\"")?;
    if format != FORMAT {
        return Err(format!(
            "\"format\" must be \"{FORMAT}\", got {}",
            quoted(format)
        ));
    }
    only(
        root,
        &["format", "id", "name", "size", "palette", "states"],
        "",
    )?;

    let id = text(field(root, "id", "")?, "\"id\"")?;
    check_id(id)?;

    let name = text(field(root, "name", "")?, "\"name\"")?;
    let one_line = !name
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'));
    if name.trim().is_empty() || name.chars().count() > MAX_NAME || !one_line {
        return Err(format!(
            "\"name\" must be 1 to {MAX_NAME} characters on one line"
        ));
    }

    let size = field(root, "size", "")?;
    let side = |v: &Value| v.as_u64().filter(|n| SIDE.contains(n));
    let (width, height) = match size.as_array().map(Vec::as_slice) {
        Some([w, h]) => side(w).zip(side(h)),
        _ => None,
    }
    .ok_or_else(|| {
        format!(
            "\"size\" must be [width, height], each an integer from {} to {}",
            SIDE.start(),
            SIDE.end()
        )
    })?;

    let colors = object(field(root, "palette", "")?, "\"palette\"")?;
    if colors.is_empty() || colors.len() > MAX_COLORS {
        return Err(format!(
            "\"palette\" must have 1 to {MAX_COLORS} colors, got {}",
            colors.len()
        ));
    }
    let mut palette = BTreeMap::new();
    for (key, color) in colors {
        let mut chars = key.chars();
        let single = matches!(
            (chars.next(), chars.next()),
            (Some(c), None) if c.is_ascii_graphic() && c != '.'
        );
        if !single {
            return Err(format!(
                "\"palette\": key {} must be one ASCII character, not \".\" and not a space",
                quoted(key)
            ));
        }
        let color = color.as_str().filter(|c| {
            c.strip_prefix('#')
                .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        });
        let Some(color) = color else {
            return Err(format!(
                "\"palette\": color of {} must be \"#rrggbb\"",
                quoted(key)
            ));
        };
        palette.insert(key.clone(), color.to_string());
    }

    let drawn = object(field(root, "states", "")?, "\"states\"")?;
    if let Some(unknown) = drawn.keys().find(|k| !STATES.contains(&k.as_str())) {
        return Err(format!(
            "\"states\": unknown state {} (allowed: {})",
            quoted(unknown),
            STATES.join(", ")
        ));
    }
    if !drawn.contains_key("idle") {
        return Err("\"states\": the \"idle\" state is required".into());
    }
    let mut states = BTreeMap::new();
    for (name, value) in drawn {
        let animation = animation(name, value, width as usize, height as usize, &palette)?;
        states.insert(name.clone(), animation);
    }

    Ok(CharacterDocument {
        format: FORMAT.into(),
        id: id.into(),
        name: name.into(),
        size: [width as u32, height as u32],
        palette,
        states,
    })
}

fn animation(
    state: &str,
    value: &Value,
    width: usize,
    height: usize,
    palette: &BTreeMap<String, String>,
) -> Result<CharacterAnimation, String> {
    let at = format!("state \"{state}\"");
    let map = object(value, &at)?;
    let prefix = format!("{at}: ");
    only(map, &["fps", "loop", "frames"], &prefix)?;

    let fps = field(map, "fps", &prefix)?
        .as_u64()
        .filter(|n| FPS.contains(n))
        .ok_or_else(|| {
            format!(
                "{at}: \"fps\" must be an integer from {} to {}",
                FPS.start(),
                FPS.end()
            )
        })?;
    let looped = match map.get("loop") {
        None => None,
        Some(v) => Some(
            v.as_bool()
                .ok_or_else(|| format!("{at}: \"loop\" must be true or false"))?,
        ),
    };
    let list = field(map, "frames", &prefix)?
        .as_array()
        .ok_or_else(|| format!("{at}: \"frames\" must be a list"))?;
    if list.is_empty() || list.len() > MAX_FRAMES {
        return Err(format!(
            "{at}: must have 1 to {MAX_FRAMES} frames, got {}",
            list.len()
        ));
    }

    let mut frames = Vec::with_capacity(list.len());
    for (f, frame) in list.iter().enumerate() {
        let at = format!("{at}, frame {}", f + 1);
        let rows = frame
            .as_array()
            .ok_or_else(|| format!("{at} must be a list of rows"))?;
        if rows.len() != height {
            return Err(format!(
                "{at}: has {} rows, expected {height} (the height)",
                rows.len()
            ));
        }
        let mut out = Vec::with_capacity(height);
        for (r, row) in rows.iter().enumerate() {
            let at = format!("{at}, row {}", r + 1);
            let row = text(row, &at)?;
            let found = row.chars().count();
            if found != width {
                return Err(format!(
                    "{at}: has {found} characters, expected {width} (the width)"
                ));
            }
            let unknown = row
                .chars()
                .enumerate()
                .find(|(_, c)| *c != '.' && !palette.contains_key(c.encode_utf8(&mut [0; 4])));
            if let Some((col, c)) = unknown {
                return Err(format!(
                    "{at}, column {}: {c:?} is not in the palette (use a palette key or \".\")",
                    col + 1
                ));
            }
            out.push(row.to_string());
        }
        frames.push(out);
    }

    Ok(CharacterAnimation {
        fps: fps as u32,
        looped,
        frames,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn frame(side: usize, fill: &str) -> Value {
        json!(vec![fill.repeat(side); side])
    }

    fn good() -> Value {
        json!({
            "format": FORMAT,
            "id": "robo-1",
            "name": "Robô",
            "size": [16, 16],
            "palette": {"a": "#00FF10", "#": "#000000"},
            "states": {
                "idle": {"fps": 2, "frames": [frame(16, "a")]},
                "done": {"fps": 12, "loop": false, "frames": [frame(16, "."), frame(16, "#")]},
            },
        })
    }

    fn check(doc: &Value) -> Result<CharacterDocument, String> {
        parse(doc.to_string().as_bytes())
    }

    /// O erro do documento bom depois de `change`.
    fn error(change: impl FnOnce(&mut Value)) -> String {
        let mut doc = good();
        change(&mut doc);
        check(&doc).expect_err("devia recusar")
    }

    #[track_caller]
    fn refused(change: impl FnOnce(&mut Value), expected: &str) {
        let message = error(change);
        assert!(message.contains(expected), "{message:?} sem {expected:?}");
    }

    #[test]
    fn aceita_um_bom_e_os_limites() {
        let c = check(&good()).unwrap();
        assert_eq!((c.id.as_str(), c.size), ("robo-1", [16, 16]));
        assert_eq!(c.states["idle"].looped, None);
        assert_eq!(c.states["done"].looped, Some(false));

        let mut doc = good();
        doc["id"] = json!("a".repeat(MAX_ID));
        doc["name"] = json!("é".repeat(MAX_NAME));
        doc["size"] = json!([32, 17]);
        doc["states"] = json!({
            "idle": {"fps": 1, "frames": vec![vec![".".repeat(32); 17]; MAX_FRAMES]},
        });
        check(&doc).unwrap();
        for state in STATES {
            doc["states"][state] = doc["states"]["idle"].clone();
        }
        doc["states"]
            .as_object_mut()
            .unwrap()
            .retain(|k, _| k == "idle" || k == "talking");
        check(&doc).unwrap();
    }

    #[test]
    fn os_embutidos_sao_validos() {
        for (id, source) in crate::characters::BUILTINS {
            let c = parse(source.as_bytes()).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(c.id, id);
        }
    }

    #[test]
    fn diz_onde_esta_o_pixel_errado() {
        assert_eq!(
            error(|d| d["states"]["done"]["frames"][1][4] = json!("######x#########")),
            "state \"done\", frame 2, row 5, column 7: 'x' is not in the palette \
             (use a palette key or \".\")"
        );
        assert_eq!(
            error(|d| d["states"]["idle"]["frames"][0][2] = json!("a".repeat(15))),
            "state \"idle\", frame 1, row 3: has 15 characters, expected 16 (the width)"
        );
        assert_eq!(
            error(|d| {
                d["states"]["idle"]["frames"][0]
                    .as_array_mut()
                    .unwrap()
                    .pop();
            }),
            "state \"idle\", frame 1: has 15 rows, expected 16 (the height)"
        );
    }

    #[test]
    fn recusa_campos_e_formato() {
        refused(|d| d["format"] = json!("aidle.character/2"), "\"format\"");
        refused(
            |d| {
                d.as_object_mut().unwrap().remove("format");
            },
            "missing field \"format\"",
        );
        refused(|d| d["author"] = json!("x"), "unknown field \"author\"");
        refused(
            |d| d["states"]["idle"]["speed"] = json!(1),
            "state \"idle\": unknown field \"speed\"",
        );
        refused(
            |d| d["states"]["dancing"] = d["states"]["idle"].clone(),
            "unknown state \"dancing\"",
        );
        refused(
            |d| {
                d["states"].as_object_mut().unwrap().remove("idle");
            },
            "\"idle\" state is required",
        );
        for missing in ["id", "name", "size", "palette", "states"] {
            refused(
                |d| {
                    d.as_object_mut().unwrap().remove(missing);
                },
                &format!("missing field \"{missing}\""),
            );
        }
        assert!(parse(b"{").unwrap_err().starts_with("invalid JSON"));
        assert!(parse(b"[]").unwrap_err().contains("must be an object"));
    }

    #[test]
    fn recusa_id_nome_e_tamanho() {
        let long = "a".repeat(MAX_ID + 1);
        for id in ["", "A", "a b", "a_b", "../x", "a/b", "é", long.as_str()] {
            refused(|d| d["id"] = json!(id), "\"id\"");
        }
        for id in ["active", "con", "lpt1"] {
            refused(|d| d["id"] = json!(id), "reserved");
        }
        let long = "n".repeat(MAX_NAME + 1);
        for name in ["", "  ", "a\nb", "a\u{2028}b", long.as_str()] {
            refused(|d| d["name"] = json!(name), "\"name\"");
        }
        refused(|d| d["name"] = json!(3), "\"name\" must be a string");
        for size in [
            json!([15, 16]),
            json!([16, 33]),
            json!([16]),
            json!([16, 16, 16]),
            json!([16.5, 16]),
            json!("16x16"),
        ] {
            refused(|d| d["size"] = size.clone(), "\"size\"");
        }
    }

    #[test]
    fn recusa_paleta() {
        for key in [".", " ", "ab", "", "é", "\t"] {
            refused(|d| d["palette"][key] = json!("#000000"), "\"palette\": key");
        }
        for color in [
            json!("red"),
            json!("#fff"),
            json!("#gggggg"),
            json!("000000"),
            json!("#0000000"),
            json!(1),
        ] {
            refused(|d| d["palette"]["a"] = color.clone(), "\"#rrggbb\"");
        }
        refused(|d| d["palette"] = json!({}), "1 to 24 colors, got 0");
        refused(
            |d| {
                for c in 'A'..='Y' {
                    d["palette"][c.to_string()] = json!("#000000");
                }
            },
            "1 to 24 colors, got 27",
        );
    }

    #[test]
    fn recusa_animacao() {
        for fps in [json!(0), json!(13), json!(2.5), json!("2")] {
            refused(|d| d["states"]["idle"]["fps"] = fps.clone(), "\"fps\"");
        }
        refused(|d| d["states"]["idle"]["loop"] = json!(1), "\"loop\"");
        refused(
            |d| d["states"]["idle"]["frames"] = json!([]),
            "1 to 12 frames, got 0",
        );
        refused(
            |d| d["states"]["idle"]["frames"] = json!(vec![frame(16, "a"); 13]),
            "1 to 12 frames, got 13",
        );
        refused(
            |d| d["states"]["idle"]["frames"] = json!(["a"]),
            "state \"idle\", frame 1 must be a list of rows",
        );
        refused(
            |d| d["states"]["idle"]["frames"][0][0] = json!(1),
            "frame 1, row 1 must be a string",
        );
        refused(|d| d["states"]["idle"] = json!([]), "must be an object");
    }

    #[test]
    fn recusa_arquivo_grande() {
        let mut bytes = good().to_string().into_bytes();
        bytes.resize(MAX_BYTES, b' ');
        parse(&bytes).unwrap();
        bytes.push(b' ');
        assert!(parse(&bytes).unwrap_err().contains("64 KB"));
    }
}
