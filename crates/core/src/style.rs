//! Window furniture shares colours and logical sizes, not the terminal's cell metrics.

use crate::{
    config::{Config, Style},
    palette::{Palette, Rgb},
    tui,
};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Shape {
    Disc,
    Leaf,
    Capsule,
    /// Portion of a clockwise ring, starting at twelve o'clock.
    Dial(f32),
}

#[derive(Clone, Copy)]
pub(crate) enum Lettering {
    Shape(Shape),
    Cell,
    Icon(Style),
    Text {
        size: f32,
        mono: bool,
    },
    /// Adjacent runs share a box. The first starts at its left edge, the rest follow the shaped advances.
    Inline {
        size: f32,
        mono: bool,
        gap: f32,
        underline: Option<(f32, Rgb)>,
    },
}

pub(crate) struct Ui<'a> {
    pub(crate) style: Style,
    pub(crate) scale: f32,
    pub(crate) accent: Rgb,
    pub(crate) surface: Rgb,
    pub(crate) rule: Rgb,
    pub(crate) muted: Rgb,
    config: &'a Config,
}

impl<'a> Ui<'a> {
    pub(crate) fn new(config: &'a Config, p: &Palette, scale: f32) -> Self {
        let style = config.style;
        let (accent, surface, rule) = match style {
            Style::Editorial => (tui::RED, 0.035, 0.24),
            Style::Silence => (tui::ACCENT, 0.0, 0.0),
            Style::Garden => (tui::GREEN, 0.05, 0.16),
            Style::Instrument => (tui::ACCENT, 0.075, 0.31),
            Style::Gameboy => (tui::ACCENT, 0.09, 0.82),
            Style::Workstation | Style::Classic => (tui::ACCENT, 0.105, 0.42),
        };
        Self { style, scale, config, accent: p.rgb(accent), surface: p.mix(surface), rule: p.mix(rule), muted: p.mix(0.69) }
    }

    pub(crate) fn px(&self, logical: f32) -> f32 {
        (logical * self.scale).round().max(1.0)
    }

    pub(crate) fn unit(&self, cell: (f32, f32)) -> (f32, f32) {
        if self.style == Style::Classic { cell } else { (self.scale * 9.0 * self.config.ui_scale, self.px(18.0)) }
    }

    pub(crate) fn title(&self) -> Lettering {
        match self.style {
            Style::Classic => Lettering::Cell,
            Style::Editorial => self.text(18.0, false),
            Style::Workstation | Style::Silence => self.text(14.0, false),
            Style::Gameboy => self.text(16.0, false),
            Style::Garden => self.text(19.0, false),
            Style::Instrument => self.text(15.0, false),
        }
    }

    pub(crate) fn inline(&self, size: f32, mono: bool, gap: f32, underline: bool) -> Lettering {
        Lettering::Inline { size: size * self.scale * self.config.ui_scale, mono, gap: self.px(gap), underline: underline.then(|| (self.px(2.0), self.accent)) }
    }

    pub(crate) fn text(&self, size: f32, mono: bool) -> Lettering {
        if self.style == Style::Classic { Lettering::Cell } else { Lettering::Text { size: size * self.scale * self.config.ui_scale, mono } }
    }
}
