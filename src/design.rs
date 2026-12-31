use crate::settings::Settings;
use eframe::egui::{self, Color32, RichText, Stroke};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub field: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub light: bool,
}
fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub const THEMES: [&str; 9] = [
    "Midnight Mint",
    "Nebula",
    "Deep Ocean",
    "Ember",
    "Rosewood",
    "Daylight",
    "Obsidian",
    "Crimson",
    "Dusk",
];
pub fn palette(index: usize) -> Palette {
    let (bg, sidebar, card, field, border, text, muted, accent) = match index {
        6 => (
            0x16171b, 0x1e1f24, 0x25262c, 0x111216, 0x303138, 0xf2f3f5, 0xb0b2bc, 0x949cff,
        ),
        7 => (
            0x0c0809, 0x210c10, 0x29191c, 0x12090c, 0x3b252b, 0xffeeee, 0xc2a7af, 0xf18c9f,
        ),
        8 => (
            0x141222, 0x221c35, 0x2b2540, 0x171321, 0x3b334d, 0xf4efff, 0xb4a9ca, 0xbe9eff,
        ),
        1 => (
            0x10101c, 0x141422, 0x1b1b2e, 0x11111f, 0x303049, 0xf0edff, 0xa6a2bf, 0xba9bff,
        ),
        2 => (
            0x0c1520, 0x0e1926, 0x142333, 0x0c1723, 0x293d51, 0xeaf4ff, 0x93a9c0, 0x6bc9ff,
        ),
        3 => (
            0x181310, 0x201915, 0x29201a, 0x19130f, 0x44362b, 0xfff0e3, 0xb9a596, 0xffb16c,
        ),
        4 => (
            0x191217, 0x21171d, 0x2b1f26, 0x1b1218, 0x47313f, 0xffedf6, 0xc0a1b2, 0xf49dc5,
        ),
        5 => (
            0xf2f5f8, 0xffffff, 0xffffff, 0xf0f3f7, 0xd9e1e8, 0x182c3c, 0x536a7c, 0x007a68,
        ),
        _ => (
            0x0d1418, 0x111b20, 0x172329, 0x0e181d, 0x2a3a42, 0xeff8f7, 0x9bb0b7, 0x65e2ba,
        ),
    };
    Palette {
        bg: c(bg),
        sidebar: c(sidebar),
        card: c(card),
        field: c(field),
        border: c(border),
        text: c(text),
        muted: c(muted),
        accent: c(accent),
        light: index == 5,
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: usize,
    pub large_text: bool,
}
impl Appearance {
    pub fn load() -> Self {
        std::fs::read(crate::audio::config_path().join("appearance.json"))
            .ok()
            .and_then(|s| serde_json::from_slice::<Self>(&s).ok())
            .filter(|s| s.theme < THEMES.len())
            .unwrap_or_default()
    }
    pub fn save(&self) -> anyhow::Result<()> {
        let dir = crate::audio::config_path();
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join("appearance.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, dir.join("appearance.json"))?;
        Ok(())
    }
    pub fn apply(&self, ctx: &egui::Context) {
        let p = palette(self.theme);
        let mut s = egui::Style {
            visuals: if p.light {
                egui::Visuals::light()
            } else {
                egui::Visuals::dark()
            },
            ..Default::default()
        };
        s.visuals.override_text_color = Some(p.text);
        s.visuals.panel_fill = p.bg;
        s.visuals.window_fill = p.card;
        s.visuals.extreme_bg_color = p.field;
        s.visuals.faint_bg_color = p.card;
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, p.border);
        s.visuals.selection.bg_fill = p.accent.gamma_multiply(0.25);
        s.visuals.selection.stroke = Stroke::new(1_f32, p.text);
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.active,
            &mut s.visuals.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(4);
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1_f32, p.text);
            w.weak_bg_fill = p.field;
            w.bg_fill = p.field;
        }
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, p.accent);
        s.visuals.widgets.hovered.weak_bg_fill = p.accent.gamma_multiply(0.12);
        s.visuals.widgets.active.bg_fill = p.accent.gamma_multiply(0.25);
        s.visuals.widgets.active.bg_stroke = Stroke::new(1_f32, p.accent);
        s.spacing.item_spacing = egui::vec2(10., 8.);
        s.spacing.button_padding = egui::vec2(12., 7.);
        s.spacing.interact_size = egui::vec2(36., 30.);
        s.spacing.slider_width = 170.;
        s.visuals.window_corner_radius = egui::CornerRadius::same(12);
        let text = if self.large_text { 17. } else { 15. };
        s.text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(30.));
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(text));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(text));
        s.text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(12.));
        ctx.set_style(s);
    }
}
pub fn card(_p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .inner_margin(12)
}
pub fn full_card<R>(ui: &mut egui::Ui, p: Palette, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let width = ui.available_width();
    card(p)
        .show(ui, |ui| {
            ui.set_min_width((width - 24.).max(0.));
            f(ui)
        })
        .inner
}
pub fn label(ui: &mut egui::Ui, text: &str, p: Palette) {
    ui.label(RichText::new(text).size(11.).strong().color(p.muted));
}
pub fn heading(ui: &mut egui::Ui, title: &str, sub: &str, p: Palette) {
    ui.label(RichText::new(title).size(23.).strong().color(p.text));
    ui.label(RichText::new(sub).color(p.muted));
    ui.add_space(10.);
}
pub fn primary(ui: &mut egui::Ui, text: &str, p: Palette, enabled: bool) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).strong().color(if p.light {
            Color32::WHITE
        } else {
            c(0x0b1a20)
        }))
        .fill(p.accent)
        .stroke(Stroke::NONE),
    )
}
pub fn pill(ui: &mut egui::Ui, text: &str, active: bool, p: Palette) {
    egui::Frame::new()
        .fill(if active {
            p.accent.gamma_multiply(0.12)
        } else {
            p.field
        })
        .corner_radius(16)
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(12.)
                    .color(if active { p.accent } else { p.muted }),
            );
        });
}
// Icons are vector strokes rather than font glyphs, so they render consistently.
pub fn icon(painter: &egui::Painter, center: egui::Pos2, kind: usize, color: Color32, size: f32) {
    let s = size / 20.;
    let point = |x: f32, y: f32| center + egui::vec2(x * s, y * s);
    let stroke = Stroke::new(1.6_f32, color);
    let rect = |x, y, w, h| egui::Rect::from_min_size(point(x, y), egui::vec2(w * s, h * s));
    match kind {
        0 => {
            for x in [-7., 2.] {
                for y in [-7., 2.] {
                    painter.rect_stroke(rect(x, y, 5., 5.), 1., stroke, egui::StrokeKind::Inside);
                }
            }
        }
        1 => {
            painter.rect_stroke(
                rect(-9., -6., 18., 12.),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            for y in [-3., 0.] {
                for x in [-6., -2., 2., 6.] {
                    painter.line_segment([point(x, y), point(x + 1., y)], stroke);
                }
            }
            painter.line_segment([point(-4., 3.), point(4., 3.)], stroke);
        }
        2 => {
            painter.add(egui::Shape::line(
                vec![
                    point(-7., 5.),
                    point(-7., -3.),
                    point(-4., -7.),
                    point(4., -7.),
                    point(7., -3.),
                    point(7., 5.),
                ],
                stroke,
            ));
            for x in [-9., 5.] {
                painter.rect_filled(rect(x, 0., 4., 7.), 2., color);
            }
        }
        3 => {
            for (x, y) in [(-6., -2.), (0., 4.), (6., -5.)] {
                painter.line_segment([point(x, -8.), point(x, 8.)], stroke);
                painter.circle_filled(point(x, y), 2.5 * s, color);
            }
        }
        4 => {
            painter.rect_stroke(
                rect(-8., -7., 16., 14.),
                3.,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.add(egui::Shape::line(
                vec![
                    point(1., -5.),
                    point(-3., 1.),
                    point(2., 1.),
                    point(-1., 5.),
                ],
                stroke,
            ));
        }
        5 => {
            painter.rect_stroke(
                rect(-8., -6., 16., 13.),
                2.,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([point(-5., -2.), point(5., -2.)], stroke);
            painter.line_segment([point(-5., 2.), point(2., 2.)], stroke);
        }
        7 => {
            painter.rect_stroke(
                rect(-6., -8., 12., 16.),
                6. * s,
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([point(0., -5.), point(0., -1.)], stroke);
            painter.line_segment([point(-6., -2.), point(6., -2.)], stroke);
        }
        _ => {
            painter.circle_stroke(center, 7. * s, stroke);
            painter.circle_filled(point(-2., -2.), 2. * s, color);
            painter.circle_filled(point(3., 1.), 2. * s, color);
        }
    }
}
#[derive(Clone, Copy)]
pub struct Preset {
    pub name: &'static str,
    pub colors: [[u8; 3]; 3],
}
pub const PRESETS: [Preset; 10] = [
    Preset {
        name: "Aurora",
        colors: [[29, 190, 174], [88, 213, 153], [116, 129, 246]],
    },
    Preset {
        name: "Synthwave",
        colors: [[235, 66, 158], [139, 87, 238], [64, 195, 255]],
    },
    Preset {
        name: "Arctic",
        colors: [[58, 129, 215], [100, 214, 242], [222, 248, 255]],
    },
    Preset {
        name: "Sunset",
        colors: [[250, 111, 62], [240, 87, 141], [139, 90, 206]],
    },
    Preset {
        name: "Ember",
        colors: [[223, 58, 46], [250, 139, 54], [255, 216, 121]],
    },
    Preset {
        name: "Forest",
        colors: [[37, 119, 91], [100, 176, 113], [197, 221, 141]],
    },
    Preset {
        name: "Rose Quartz",
        colors: [[219, 111, 165], [241, 170, 195], [243, 212, 229]],
    },
    Preset {
        name: "Electric",
        colors: [[161, 238, 54], [37, 216, 185], [62, 171, 245]],
    },
    Preset {
        name: "Lavender",
        colors: [[126, 111, 212], [181, 155, 240], [220, 204, 255]],
    },
    Preset {
        name: "Moonlight",
        colors: [[120, 140, 158], [181, 199, 210], [237, 242, 248]],
    },
];
#[derive(Clone)]
pub struct Keycap {
    pub label: String,
    pub usage: u8,
    pub x: f32,
    pub y: f32,
    pub w: f32,
}
pub fn layout() -> &'static [Keycap] {
    static LAYOUT: OnceLock<Vec<Keycap>> = OnceLock::new();
    LAYOUT.get_or_init(|| {
        let mut all = vec![];
    let mut row = |y: f32, keys: Vec<(&str, u8, f32)>| {
        let mut x = 0.;
        for (label, usage, w) in keys {
            all.push(Keycap {
                label: label.into(),
                usage,
                x,
                y,
                w,
            });
            x += w;
        }
    };
    row(
        0.,
        vec![
            ("Esc", 0x29, 1.5),
            ("F1", 0x3a, 1.),
            ("F2", 0x3b, 1.),
            ("F3", 0x3c, 1.),
            ("F4", 0x3d, 1.2),
            ("F5", 0x3e, 1.),
            ("F6", 0x3f, 1.),
            ("F7", 0x40, 1.),
            ("F8", 0x41, 1.2),
            ("F9", 0x42, 1.),
            ("F10", 0x43, 1.),
            ("F11", 0x44, 1.),
            ("F12", 0x45, 1.1),
        ],
    );
    row(
        1.25,
        vec![
            ("`", 0x35, 1.),
            ("1", 0x1e, 1.),
            ("2", 0x1f, 1.),
            ("3", 0x20, 1.),
            ("4", 0x21, 1.),
            ("5", 0x22, 1.),
            ("6", 0x23, 1.),
            ("7", 0x24, 1.),
            ("8", 0x25, 1.),
            ("9", 0x26, 1.),
            ("0", 0x27, 1.),
            ("-", 0x2d, 1.),
            ("=", 0x2e, 1.),
            ("Back", 0x2a, 2.),
        ],
    );
    row(
        2.25,
        vec![
            ("Tab", 0x2b, 1.5),
            ("Q", 0x14, 1.),
            ("W", 0x1a, 1.),
            ("E", 0x08, 1.),
            ("R", 0x15, 1.),
            ("T", 0x17, 1.),
            ("Y", 0x1c, 1.),
            ("U", 0x18, 1.),
            ("I", 0x0c, 1.),
            ("O", 0x12, 1.),
            ("P", 0x13, 1.),
            ("[", 0x2f, 1.),
            ("]", 0x30, 1.),
            ("\\", 0x31, 1.5),
        ],
    );
    row(
        3.25,
        vec![
            ("Caps", 0x39, 1.75),
            ("A", 0x04, 1.),
            ("S", 0x16, 1.),
            ("D", 0x07, 1.),
            ("F", 0x09, 1.),
            ("G", 0x0a, 1.),
            ("H", 0x0b, 1.),
            ("J", 0x0d, 1.),
            ("K", 0x0e, 1.),
            ("L", 0x0f, 1.),
            (";", 0x33, 1.),
            ("'", 0x34, 1.),
            ("Enter", 0x28, 2.25),
        ],
    );
    row(
        4.25,
        vec![
            ("Shift", 0xe1, 2.25),
            ("Z", 0x1d, 1.),
            ("X", 0x1b, 1.),
            ("C", 0x06, 1.),
            ("V", 0x19, 1.),
            ("B", 0x05, 1.),
            ("N", 0x11, 1.),
            ("M", 0x10, 1.),
            (",", 0x36, 1.),
            (".", 0x37, 1.),
            ("/", 0x38, 1.),
            ("Shift", 0xe5, 2.75),
        ],
    );
    row(
        5.25,
        vec![
            ("Ctrl", 0xe0, 1.25),
            ("Win", 0xe3, 1.25),
            ("Alt", 0xe2, 1.25),
            ("Space", 0x2c, 6.25),
            ("Alt", 0xe6, 1.25),
            ("Win", 0xe7, 1.25),
            ("Ctrl", 0xe4, 2.5),
        ],
    );
    for (label, usage, x, y) in [
        ("Prt", 0x46, 15.5, 0.),
        ("Scr", 0x47, 16.5, 0.),
        ("Pau", 0x48, 17.5, 0.),
        ("Ins", 0x49, 15.5, 1.25),
        ("Home", 0x4a, 16.5, 1.25),
        ("PgU", 0x4b, 17.5, 1.25),
        ("Del", 0x4c, 15.5, 2.25),
        ("End", 0x4d, 16.5, 2.25),
        ("PgD", 0x4e, 17.5, 2.25),
        ("Up", 0x52, 16.5, 4.25),
        ("Left", 0x50, 15.5, 5.25),
        ("Down", 0x51, 16.5, 5.25),
        ("Right", 0x4f, 17.5, 5.25),
    ] {
        all.push(Keycap {
            label: label.into(),
            usage,
            x,
            y,
            w: 1.,
        });
    }
    for (y, keys) in [
        (1.25, [("Num", 0x53), ("/", 0x54), ("*", 0x55), ("-", 0x56)]),
        (2.25, [("7", 0x5f), ("8", 0x60), ("9", 0x61), ("+", 0x57)]),
        (3.25, [("4", 0x5c), ("5", 0x5d), ("6", 0x5e), ("", 0)]),
        (4.25, [("1", 0x59), ("2", 0x5a), ("3", 0x5b), ("Ent", 0x58)]),
        (5.25, [("0", 0x62), ("", 0), (".", 0x63), ("", 0)]),
    ] {
        for (i, (label, usage)) in keys.iter().enumerate() {
            if *usage != 0 {
                all.push(Keycap {
                    label: (*label).into(),
                    usage: *usage,
                    x: 19. + i as f32,
                    y,
                    w: if *usage == 0x62 { 2. } else { 1. },
                });
            }
        }
    }
        all
    })
}
pub fn apply_preset(settings: &mut Settings, preset: Preset) {
    settings.color = preset.colors[0];
    settings.effect = "Static".into();
    settings.overrides = layout()
        .iter()
        .map(|key| {
            let t = (key.x / 22.).clamp(0., 1.);
            let segment = if t < 0.5 { 0 } else { 1 };
            let f = if t < 0.5 { t * 2. } else { (t - 0.5) * 2. };
            let mut color = [0; 3];
            for (i, v) in color.iter_mut().enumerate() {
                *v = (preset.colors[segment][i] as f32 * (1. - f)
                    + preset.colors[segment + 1][i] as f32 * f)
                    .round() as u8;
            }
            (key.usage, color)
        })
        .collect();
}
pub fn swatch(ui: &mut egui::Ui, preset: Preset, p: Palette) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(egui::vec2(133., 68.), egui::Sense::click());
    let painter = ui.painter();
    painter.rect_filled(r, 9., p.field);
    painter.rect_stroke(
        r,
        9.,
        Stroke::new(
            1_f32,
            if response.hovered() {
                p.accent
            } else {
                p.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    for (i, color) in preset.colors.iter().enumerate() {
        let x = r.left() + 12. + i as f32 * 36.;
        painter.rect_filled(
            egui::Rect::from_min_size(egui::pos2(x, r.top() + 11.), egui::vec2(31., 15.)),
            4.,
            Color32::from_rgb(color[0], color[1], color[2]),
        );
    }
    painter.text(
        r.left_bottom() + egui::vec2(12., -13.),
        egui::Align2::LEFT_CENTER,
        preset.name,
        egui::FontId::proportional(12.),
        p.text,
    );
    response
}
pub fn keyboard(
    ui: &mut egui::Ui,
    settings: &Settings,
    selected: Option<u8>,
    p: Palette,
) -> Option<u8> {
    let unit = (ui.available_width() / 23.).min(39.);
    let size = egui::vec2(unit * 23., unit * 6.4);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut chosen = None;
    let seconds = ui.input(|i| i.time) as f32;
    let frame = crate::lighting::frame(settings, seconds);
    if settings.effect != "Static" {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    }
    for key in layout() {
        let r = egui::Rect::from_min_size(
            rect.min + egui::vec2(key.x * unit, key.y * unit),
            egui::vec2(key.w * unit - 3., unit - 3.),
        );
        let color = frame
            .overrides
            .iter()
            .find(|(k, _)| *k == key.usage)
            .map(|(_, c)| *c)
            .unwrap_or(frame.color);
        let color = Color32::from_rgb(color[0], color[1], color[2]);
        let response = ui.interact(r, ui.id().with(("keycap", key.usage)), egui::Sense::click());
        ui.painter().rect_filled(r, 4., p.field);
        ui.painter().rect_stroke(
            r,
            4.,
            Stroke::new(
                if selected == Some(key.usage) {
                    2.
                } else {
                    1_f32
                },
                if selected == Some(key.usage) || response.hovered() {
                    p.text
                } else {
                    color.gamma_multiply(0.65 * frame.brightness)
                },
            ),
            egui::StrokeKind::Inside,
        );
        ui.painter().line_segment(
            [
                r.left_bottom() + egui::vec2(4., -3.),
                r.right_bottom() + egui::vec2(-4., -3.),
            ],
            Stroke::new(2_f32, color.gamma_multiply(frame.brightness)),
        );
        if unit > 26. {
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                &key.label,
                egui::FontId::proportional(if key.label.len() > 3 { 9. } else { 11. }),
                p.text,
            );
        }
        if response.clicked() {
            chosen = Some(key.usage);
        }
        response.on_hover_text(&key.label);
    }
    chosen
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preset_usage_ids_are_unique() {
        let mut s = Settings::default();
        for p in PRESETS {
            apply_preset(&mut s, p);
            s.validate().unwrap();
            let unique: std::collections::HashSet<_> =
                s.overrides.iter().map(|(id, _)| *id).collect();
            assert_eq!(unique.len(), s.overrides.len());
            assert!(s.overrides.len() > 90);
        }
    }
}

pub fn backdrop(painter: &egui::Painter, rect: egui::Rect, p: Palette) {
    let mut mesh = egui::Mesh::default();
    let tint = p
        .sidebar
        .lerp_to_gamma(p.accent, if p.light { 0.035 } else { 0.075 });
    for (pos, color) in [
        (rect.left_top(), tint),
        (rect.right_top(), p.bg),
        (rect.right_bottom(), p.bg),
        (rect.left_bottom(), p.sidebar),
    ] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}
