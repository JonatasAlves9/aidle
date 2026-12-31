// SPDX-License-Identifier: AGPL-3.0-or-later

//! A folha de sprites de um personagem em PNG, para quem desenha (a IA do conductor) olhar o
//! próprio desenho.
//!
//! Uma linha por estado, na ordem de [`STATES`], com o nome em cima; uma coluna por quadro,
//! da esquerda para a direita. O transparente aparece num xadrez cinza de meio-tom, em blocos de
//! 4 pixels do desenho, para que tanto traços escuros quanto claros se destaquem.

use super::format::{CharacterDocument, STATES};

/// Lado máximo da imagem: acima disto o modelo a reduziria de qualquer jeito.
pub const MAX_SIDE: u32 = 1536;
pub const DEFAULT_SCALE: u32 = 6;
pub const MAX_SCALE: u32 = 12;

const PAD: u32 = 8;
/// Pixels de tela por pixel da fonte dos rótulos (3x5).
const FONT_SCALE: u32 = 2;
const LABEL_HEIGHT: u32 = 5 * FONT_SCALE;
const LABEL_GAP: u32 = 4;
/// Lado de um quadrado do xadrez, em pixels do desenho.
const CHECK: u32 = 4;

const BACKGROUND: [u8; 3] = [0x26, 0x26, 0x2b];
const LABEL: [u8; 3] = [0xf2, 0xf2, 0xf2];
const CHECKER: [[u8; 3]; 2] = [[0x6c, 0x6c, 0x76], [0x86, 0x86, 0x90]];

#[derive(Debug)]
pub struct Preview {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
}

/// Os estados desenhados no personagem, na ordem de [`STATES`].
pub fn drawn_states(doc: &CharacterDocument) -> Vec<&'static str> {
    STATES
        .into_iter()
        .filter(|s| doc.states.contains_key(*s))
        .collect()
}

/// Desenha os `states` pedidos (os que o documento não tem são ignorados). `scale` é reduzido
/// até a imagem caber em [`MAX_SIDE`].
pub fn render(
    doc: &CharacterDocument,
    states: &[&str],
    scale: Option<u32>,
) -> Result<Preview, String> {
    let rows: Vec<_> = states
        .iter()
        .filter_map(|name| doc.states.get(*name).map(|a| (*name, a)))
        .collect();
    let columns = rows
        .iter()
        .map(|(_, a)| a.frames.len() as u32)
        .max()
        .ok_or("nothing to draw")?;
    let label_width = rows
        .iter()
        .map(|(n, _)| n.len() as u32 * 4 * FONT_SCALE)
        .max()
        .unwrap_or(0);

    let [w, h] = doc.size;
    let size = |s: u32| {
        let width = (PAD + columns * (w * s + PAD)).max(label_width + 2 * PAD);
        let height = PAD + rows.len() as u32 * (LABEL_HEIGHT + LABEL_GAP + h * s + PAD);
        (width, height)
    };
    let mut scale = scale.unwrap_or(DEFAULT_SCALE).clamp(1, MAX_SCALE);
    while scale > 1 && (size(scale).0 > MAX_SIDE || size(scale).1 > MAX_SIDE) {
        scale -= 1;
    }
    let (width, height) = size(scale);

    let mut image = Image {
        width,
        pixels: BACKGROUND.repeat((width * height) as usize),
    };
    let mut top = PAD;
    for (name, animation) in rows {
        image.text(PAD, top, name);
        top += LABEL_HEIGHT + LABEL_GAP;
        for (f, frame) in animation.frames.iter().enumerate() {
            let left = PAD + f as u32 * (w * scale + PAD);
            for (y, row) in (0..h).zip(frame) {
                for (x, key) in (0..w).zip(row.chars()) {
                    let color = doc
                        .palette
                        .get(key.encode_utf8(&mut [0; 4]) as &str)
                        .and_then(|c| rgb(c))
                        .unwrap_or(CHECKER[((x / CHECK + y / CHECK) % 2) as usize]);
                    image.fill(left + x * scale, top + y * scale, scale, color);
                }
            }
        }
        top += h * scale + PAD;
    }

    Ok(Preview {
        png: encode(width, height, &image.pixels)?,
        width,
        height,
        scale,
    })
}

/// `#rrggbb` para bytes.
fn rgb(color: &str) -> Option<[u8; 3]> {
    let n = u32::from_str_radix(color.strip_prefix('#')?, 16).ok()?;
    let [_, r, g, b] = n.to_be_bytes();
    Some([r, g, b])
}

fn encode(width: u32, height: u32, rgb: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut w| {
            w.write_image_data(rgb)?;
            w.finish()
        })
        .map_err(|e| format!("png: {e}"))?;
    Ok(out)
}

struct Image {
    width: u32,
    pixels: Vec<u8>,
}

impl Image {
    fn fill(&mut self, x: u32, y: u32, side: u32, color: [u8; 3]) {
        for row in y..y + side {
            let start = ((row * self.width + x) * 3) as usize;
            for pixel in self.pixels[start..start + side as usize * 3].chunks_exact_mut(3) {
                pixel.copy_from_slice(&color);
            }
        }
    }

    fn text(&mut self, x: u32, y: u32, text: &str) {
        for (i, letter) in text.chars().enumerate() {
            let left = x + i as u32 * 4 * FONT_SCALE;
            for (row, bits) in (0..).zip(glyph(letter)) {
                for col in 0..3 {
                    if bits & (0b100 >> col) != 0 {
                        self.fill(
                            left + col * FONT_SCALE,
                            y + row * FONT_SCALE,
                            FONT_SCALE,
                            LABEL,
                        );
                    }
                }
            }
        }
    }
}

/// Fonte 3x5 só com as letras dos nomes dos estados.
fn glyph(letter: char) -> [u8; 5] {
    match letter {
        'a' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'd' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'e' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'g' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'h' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'i' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'k' => [0b101, 0b101, 0b110, 0b101, 0b101],
        'l' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'n' => [0b110, 0b101, 0b101, 0b101, 0b101],
        'o' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'p' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'r' => [0b110, 0b101, 0b110, 0b101, 0b101],
        's' => [0b011, 0b100, 0b010, 0b001, 0b110],
        't' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'w' => [0b101, 0b101, 0b101, 0b111, 0b101],
        _ => [0; 5],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::characters::format::parse;
    use serde_json::json;

    /// `(largura, altura, pixels RGB)`.
    fn decode(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgb);
        (info.width, info.height, pixels)
    }

    fn document(side: usize, frames: usize, states: &[&str]) -> CharacterDocument {
        // primeiro pixel vermelho, o segundo azul, o resto transparente
        let mut frame = vec![".".repeat(side); side];
        frame[0] = format!("rb{}", ".".repeat(side - 2));
        let states: serde_json::Map<_, _> = states
            .iter()
            .map(|s| {
                let a = json!({"fps": 1, "frames": vec![frame.clone(); frames]});
                (s.to_string(), a)
            })
            .collect();
        let doc = json!({"format": "aidle.character/1", "id": "t", "name": "T",
            "size": [side, side], "palette": {"r": "#ff0000", "b": "#0000ff"}, "states": states});
        parse(doc.to_string().as_bytes()).unwrap()
    }

    fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
        let at = ((y * width + x) * 3) as usize;
        pixels[at..at + 3].try_into().unwrap()
    }

    #[test]
    fn o_png_tem_as_medidas_e_os_pixels_do_desenho() {
        let doc = document(16, 2, &["idle", "done"]);
        let p = render(&doc, &drawn_states(&doc), Some(4)).unwrap();
        let (w, h, pixels) = decode(&p.png);
        assert_eq!((w, h, p.scale), (p.width, p.height, 4));
        assert_eq!(w, 8 + 2 * (64 + 8));
        assert_eq!(h, 8 + 2 * (10 + 4 + 64 + 8));
        let top = 8 + 10 + 4;
        for (row, frame) in [(0, 0), (0, 1), (1, 1)] {
            let (x, y) = (8 + frame * 72, top + row * 86);
            assert_eq!(pixel(&pixels, w, x, y), [255, 0, 0]);
            assert_eq!(pixel(&pixels, w, x + 3, y + 3), [255, 0, 0]);
            assert_eq!(pixel(&pixels, w, x + 4, y), [0, 0, 255]);
            assert_eq!(pixel(&pixels, w, x + 8, y), CHECKER[0]);
        }
        // o rótulo "idle" tem pixels claros na primeira linha
        assert!((8..8 + 6).any(|x| pixel(&pixels, w, x, 8) == LABEL));
    }

    #[test]
    fn reduz_a_escala_ate_caber() {
        // 4 estados: os 8 estourariam o limite de 64 KB do formato
        let doc = document(32, 12, &STATES[..4]);
        let p = render(&doc, &drawn_states(&doc), Some(MAX_SCALE)).unwrap();
        assert!(p.width <= MAX_SIDE && p.height <= MAX_SIDE, "{p:?}");
        assert!(p.scale >= 1 && p.scale < MAX_SCALE);
        assert_eq!(decode(&p.png).0, p.width);
    }

    #[test]
    fn so_os_estados_pedidos_e_que_existem() {
        let doc = document(16, 1, &["idle", "done"]);
        let one = render(&doc, &["done"], Some(1)).unwrap();
        assert_eq!(one.height, 8 + 10 + 4 + 16 + 8);
        assert!(render(&doc, &["error"], None).is_err());
    }

    #[test]
    fn a_fonte_cobre_os_nomes_dos_estados() {
        for c in STATES.iter().flat_map(|s| s.chars()) {
            assert_ne!(glyph(c), [0; 5], "{c}");
        }
    }
}
