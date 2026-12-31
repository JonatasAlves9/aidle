// SPDX-License-Identifier: AGPL-3.0-or-later

//! Onde a janela do mascote fica. Contas puras, numa unidade global qualquer (pontos no macOS,
//! pixels nos outros): `k` converte os tamanhos lógicos para ela.
//!
//! A âncora é o canto de cima à esquerda da caixa do personagem. A janela cresce a partir dela
//! para o lado da tela que tem espaço, e o personagem fica num canto da janela.

/// Lado da caixa do personagem: o maior desenho (32 px) na escala 4, mais a folga.
pub const CHARACTER: f64 = 144.0;
/// Distância das bordas na posição inicial.
const MARGIN: f64 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Só o personagem: o resto da tela continua clicável.
    #[default]
    Sprite,
    /// Personagem e balão.
    Bubble,
    /// A mini conversa.
    Chat,
}

impl Mode {
    pub fn size(self) -> (f64, f64) {
        match self {
            Mode::Sprite => (CHARACTER, CHARACTER),
            Mode::Bubble => (CHARACTER + 300.0, CHARACTER),
            Mode::Chat => (460.0, 700.0),
        }
    }
}

/// O canto da janela em que o personagem está.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize)]
pub struct Layout {
    pub right: bool,
    pub bottom: bool,
}

fn distance(area: &Rect, p: Point) -> f64 {
    let dx = (area.x - p.x).max(p.x - (area.x + area.w)).max(0.0);
    let dy = (area.y - p.y).max(p.y - (area.y + area.h)).max(0.0);
    dx * dx + dy * dy
}

/// A área de trabalho que contém o ponto, ou a mais próxima.
fn nearest(areas: &[Rect], p: Point) -> Option<Rect> {
    areas
        .iter()
        .copied()
        .min_by(|a, b| distance(a, p).total_cmp(&distance(b, p)))
}

fn center(anchor: Point, k: f64) -> Point {
    let half = CHARACTER * k / 2.0;
    Point {
        x: anchor.x + half,
        y: anchor.y + half,
    }
}

/// Como `clamp`, mas sem estourar quando a janela é maior que a área.
fn within(value: f64, min: f64, max: f64) -> f64 {
    value.min(max).max(min)
}

/// Traz o personagem inteiro para dentro de uma das telas (um monitor pode ter sumido).
pub fn clamp_anchor(anchor: Point, k: f64, areas: &[Rect]) -> Point {
    let Some(area) = nearest(areas, center(anchor, k)) else {
        return anchor;
    };
    let side = CHARACTER * k;
    Point {
        x: within(anchor.x, area.x, area.x + area.w - side),
        y: within(anchor.y, area.y, area.y + area.h - side),
    }
}

/// Embaixo, à direita, na primeira área (a principal).
pub fn default_anchor(k: f64, area: Rect) -> Point {
    let side = (CHARACTER + MARGIN) * k;
    Point {
        x: area.x + area.w - side,
        y: area.y + area.h - side,
    }
}

/// O retângulo da janela e onde o personagem fica nela.
pub fn frame(anchor: Point, mode: Mode, k: f64, areas: &[Rect]) -> (Rect, Layout) {
    let (w, h) = mode.size();
    let (mut w, mut h, side) = (w * k, h * k, CHARACTER * k);
    let middle = center(anchor, k);
    let area = nearest(areas, middle);
    let layout = area.map_or(
        Layout {
            right: true,
            bottom: true,
        },
        |a| Layout {
            right: middle.x > a.x + a.w / 2.0,
            bottom: middle.y > a.y + a.h / 2.0,
        },
    );
    if let Some(a) = area {
        (w, h) = (w.min(a.w), h.min(a.h));
    }
    let mut x = if layout.right {
        anchor.x + side - w
    } else {
        anchor.x
    };
    let mut y = if layout.bottom {
        anchor.y + side - h
    } else {
        anchor.y
    };
    if let Some(a) = area {
        x = within(x, a.x, a.x + a.w - w);
        y = within(y, a.y, a.y + a.h - h);
    }
    (Rect { x, y, w, h }, layout)
}

/// A âncora de uma janela que o usuário arrastou.
pub fn anchor_of(window: Rect, layout: Layout, k: f64) -> Point {
    let side = CHARACTER * k;
    Point {
        x: if layout.right {
            window.x + window.w - side
        } else {
            window.x
        },
        y: if layout.bottom {
            window.y + window.h - side
        } else {
            window.y
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 25.0,
        w: 1440.0,
        h: 875.0,
    };
    const LEFT: Rect = Rect {
        x: -1920.0,
        y: 0.0,
        w: 1920.0,
        h: 1080.0,
    };

    fn at(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn expanding_keeps_the_character_in_place_and_grows_toward_the_room() {
        for anchor in [
            at(40.0, 60.0),
            at(1250.0, 60.0),
            at(40.0, 700.0),
            at(1250.0, 700.0),
        ] {
            for mode in [Mode::Sprite, Mode::Bubble, Mode::Chat] {
                let (window, layout) = frame(anchor, mode, 1.0, &[SCREEN]);
                assert_eq!(
                    anchor_of(window, layout, 1.0),
                    anchor,
                    "{mode:?} {anchor:?}"
                );
            }
        }
        assert_eq!(
            frame(at(1250.0, 700.0), Mode::Chat, 1.0, &[SCREEN]).1,
            Layout {
                right: true,
                bottom: true
            }
        );
        assert_eq!(
            frame(at(40.0, 60.0), Mode::Chat, 1.0, &[SCREEN]).1,
            Layout {
                right: false,
                bottom: false
            }
        );
    }

    #[test]
    fn the_window_stays_on_screen_when_there_is_not_enough_room() {
        let (window, _) = frame(at(650.0, 400.0), Mode::Chat, 1.0, &[SCREEN]);
        assert!(window.y >= SCREEN.y && window.y + window.h <= SCREEN.y + SCREEN.h);
        let small = Rect {
            x: 0.0,
            y: 0.0,
            w: 300.0,
            h: 400.0,
        };
        let (window, _) = frame(at(0.0, 0.0), Mode::Chat, 1.0, &[small]);
        assert_eq!(window, small);
    }

    #[test]
    fn a_saved_position_is_brought_back_to_a_visible_screen() {
        // o monitor da esquerda sumiu
        assert_eq!(
            clamp_anchor(at(-900.0, 500.0), 1.0, &[SCREEN]),
            at(0.0, 500.0)
        );
        assert_eq!(
            clamp_anchor(at(-900.0, 500.0), 1.0, &[SCREEN, LEFT]),
            at(-900.0, 500.0)
        );
        assert_eq!(
            clamp_anchor(at(5000.0, 5000.0), 1.0, &[SCREEN]),
            at(1296.0, 756.0)
        );
        assert_eq!(clamp_anchor(at(10.0, 0.0), 1.0, &[]), at(10.0, 0.0));
    }

    #[test]
    fn scaled_screens_use_scaled_sizes() {
        let area = Rect {
            x: 0.0,
            y: 0.0,
            w: 2880.0,
            h: 1800.0,
        };
        let anchor = default_anchor(2.0, area);
        assert_eq!(anchor, at(2544.0, 1464.0));
        let (window, _) = frame(anchor, Mode::Chat, 2.0, &[area]);
        let (w, h) = Mode::Chat.size();
        assert_eq!((window.w, window.h), (w * 2.0, h * 2.0));
    }
}
