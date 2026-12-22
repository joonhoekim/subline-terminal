//! A shared activity frame for graphical and cell-based clients. Each client
//! samples its own monotonic clock. Nothing here travels over the wire.

use super::TextEffect;
use std::time::Duration;

// Three adjacent dots travel clockwise around the eight positions of a cell.
const ORBIT: [&str; 8] = ["⠋", "⠙", "⠸", "⢰", "⣠", "⣄", "⡆", "⠇"];
const STEP: Duration = Duration::from_millis(150);

/// Single-cell loops keep labels, selection and pointer targets stationary.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionStyle {
    #[default]
    Orbit,
    Tide,
    Bloom,
    Ripple,
    Moon,
    Comet,
    Prism,
    Scan,
}

impl MotionStyle {
    pub const ALL: [Self; 8] = [Self::Orbit, Self::Tide, Self::Bloom, Self::Ripple, Self::Moon, Self::Comet, Self::Prism, Self::Scan];

    pub const NAMES: &'static [&'static str] = &["orbit", "tide", "bloom", "ripple", "moon", "comet", "prism", "scan"];

    pub fn key(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.key().eq_ignore_ascii_case(name))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Orbit => "Orbit",
            Self::Tide => "Tide",
            Self::Bloom => "Bloom",
            Self::Ripple => "Ripple",
            Self::Moon => "Moon",
            Self::Comet => "Comet",
            Self::Prism => "Prism",
            Self::Scan => "Scan",
        }
    }

    pub fn glyph(self, frame: Motion) -> &'static str {
        self.frames()[frame.index()]
    }

    pub fn frames(self) -> [&'static str; 8] {
        match self {
            Self::Orbit => ORBIT,
            Self::Tide => ["▁", "▂", "▄", "▆", "█", "▆", "▄", "▂"],
            Self::Bloom => ["✧", "✦", "✶", "✷", "✹", "✷", "✶", "✦"],
            Self::Ripple => ["·", "∘", "○", "◎", "◉", "◎", "○", "∘"],
            Self::Moon => ["◐", "◓", "◑", "◒", "◐", "◓", "◑", "◒"],
            Self::Comet => ["⠁", "⠉", "⠙", "⠸", "⢰", "⣠", "⣀", "⡀"],
            Self::Prism => ["◇", "◈", "◆", "◈", "◇", "◊", "♦", "◊"],
            Self::Scan => ["⠉", "⠛", "⠒", "⠶", "⠤", "⣤", "⣀", "⣉"],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Motion {
    style: MotionStyle,
    pub(super) step: u8,
    pub(super) working: TextEffect,
    pub(super) waiting: TextEffect,
}

impl Default for Motion {
    fn default() -> Self {
        Self { style: MotionStyle::default(), step: 0, working: TextEffect::default(), waiting: TextEffect::Breathe }
    }
}

impl Motion {
    pub(super) const CYCLE: u8 = 24;

    /// Sampling by elapsed time lets slow clients skip frames without queuing work.
    pub fn at(elapsed: Duration) -> Self {
        Self::at_tick(elapsed, Duration::ZERO)
    }

    /// Keep each step visible for at least one refresh on slower event loops.
    pub fn at_tick(elapsed: Duration, tick: Duration) -> Self {
        let step = tick.as_nanos().max(STEP.as_nanos());
        let tick = elapsed.as_nanos() / step;
        Self { step: (tick % u128::from(Self::CYCLE)) as u8, ..Self::default() }
    }

    pub fn until_next(elapsed: Duration) -> Duration {
        let step = STEP.as_nanos();
        Duration::from_nanos((step - elapsed.as_nanos() % step) as u64)
    }

    /// Index into the preview strip, shared by all styles.
    pub fn index(self) -> usize {
        usize::from(self.step) % ORBIT.len()
    }

    pub fn with_style(self, style: MotionStyle) -> Self {
        Self { style, ..self }
    }

    pub fn glyph(self) -> &'static str {
        self.style.glyph(self)
    }

    /// A light stays visible at the dimmest point of its cycle.
    pub fn intensity(self) -> f32 {
        let phase = self.index() as f32 / ORBIT.len() as f32;
        0.5 + 0.5 * Self::ease((2.0 * phase - 1.0).abs())
    }

    pub fn ease(fraction: f32) -> f32 {
        let t = fraction.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deadline_is_the_next_change_even_after_skipping_frames() {
        for at in [Duration::ZERO, Duration::from_nanos(149_999_999), Duration::from_secs(86_400) + Duration::from_millis(117)] {
            let end = at + Motion::until_next(at);
            assert_eq!(Motion::at(at), Motion::at(end - Duration::from_nanos(1)));
            assert_ne!(Motion::at(at), Motion::at(end));
        }
        assert_eq!(Motion::at(Duration::from_millis(1200)).glyph(), Motion::default().glyph());
        assert_eq!(Motion::at(Duration::from_millis(3600)), Motion::default());
    }

    #[test]
    fn style_keys_round_trip_and_match_the_labels() {
        for style in MotionStyle::ALL {
            assert_eq!(style.key(), style.name().to_ascii_lowercase());
            assert_eq!(MotionStyle::named(style.key()), Some(style));
            assert_eq!(MotionStyle::named(style.name()), Some(style));
        }
        assert_eq!(MotionStyle::named("unknown"), None);
    }

    #[test]
    fn one_cell_and_a_visible_light_at_every_step() {
        for (i, glyph) in ORBIT.iter().enumerate() {
            let frame = Motion::at(Duration::from_millis(i as u64 * 150));
            assert_eq!(frame.glyph(), *glyph);
            let tick = Duration::from_millis(500);
            assert_eq!(Motion::at_tick(tick * i as u32, tick), frame);
            assert_eq!(glyph.chars().count(), 1);
            assert!((0.5..=1.0).contains(&frame.intensity()));
            assert_ne!(frame.glyph(), ORBIT[(i + 1) % ORBIT.len()]);
        }
        assert_eq!(Motion::default().intensity(), 1.0);
        assert_eq!(Motion::at(Duration::from_millis(600)).intensity(), 0.5);
    }
}
