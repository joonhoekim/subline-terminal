//! Colour changes for a line of status text. Clients keep their own theme,
//! glyph layout and hit targets. The same phase drives all visible labels.

use super::{Motion, State};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TextEffect {
    #[default]
    Highlight,
    Aurora,
    Breathe,
    Echo,
    Reveal,
    Finish,
    Off,
}

impl TextEffect {
    pub const ALL: [Self; 7] = [Self::Highlight, Self::Aurora, Self::Breathe, Self::Echo, Self::Reveal, Self::Finish, Self::Off];
    pub const NAMES: &'static [&'static str] = &["highlight", "aurora", "breathe", "echo", "reveal", "finish", "off"];

    pub fn key(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Highlight => "Highlight",
            Self::Aurora => "Aurora",
            Self::Breathe => "Breathe",
            Self::Echo => "Echo",
            Self::Reveal => "Reveal",
            Self::Finish => "Finish",
            Self::Off => "Off",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.key().eq_ignore_ascii_case(name))
    }
}

/// Mix the label colour towards the accent, secondary colour and peak, in that order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextTint {
    pub accent: f32,
    pub secondary: f32,
    pub peak: f32,
}

impl Motion {
    pub fn with_text(mut self, working: TextEffect, waiting: TextEffect) -> Self {
        self.working = working;
        self.waiting = waiting;
        self
    }

    pub fn effect(self, state: State) -> TextEffect {
        match state {
            State::Working => self.working,
            State::Waiting => self.waiting,
            _ => TextEffect::Off,
        }
    }

    /// Sample once per grapheme at the centre of its occupied cells, or in
    /// pixels for a shaped line. No time or colour depends on UTF-8 byte length.
    pub fn tint(self, state: State, start: usize, width: usize, total: usize) -> TextTint {
        let x = ((start as f32 + width as f32 * 0.5) / total.max(1) as f32).clamp(0.0, 1.0);
        let t = f32::from(self.step) / f32::from(Self::CYCLE);
        let mut tint = TextTint::default();
        match self.effect(state) {
            TextEffect::Highlight => {
                let d = (x - (t * 1.6 - 0.18)).abs();
                tint.accent = Self::ease(1.0 - d / 0.24);
                tint.peak = Self::ease(1.0 - d / 0.11);
            }
            TextEffect::Aurora => {
                let phase = (x * 0.72 - t).rem_euclid(1.0);
                tint.accent = Self::ease((phase * 2.0 - 1.0).abs());
                tint.secondary = Self::ease(1.0 - (phase * 3.0 - 1.5).abs());
            }
            TextEffect::Breathe => {
                let pulse = Self::ease(1.0 - (2.0 * t - 1.0).abs());
                tint.accent = 0.55 * pulse;
                tint.peak = 0.45 * pulse;
            }
            TextEffect::Echo => {
                let d = ((2.0 * x - 1.0).abs() - (t * 1.6 - 0.18)).abs();
                tint.secondary = Self::ease(1.0 - d / 0.28);
                tint.peak = 0.6 * Self::ease(1.0 - d / 0.13);
            }
            TextEffect::Reveal => {
                tint.peak = Self::ease((t - 0.5 * x) * 5.0) * Self::ease((1.0 - t) * 4.0);
            }
            TextEffect::Finish => {
                let age = t - 0.25 * x;
                tint.accent = Self::ease(age * 10.0) * Self::ease((0.65 - age) * 3.0);
            }
            TextEffect::Off => {}
        }
        tint
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn moving_text_is_limited_to_work_and_requests_for_an_answer() {
        let first = Motion::default();
        assert_eq!(first.effect(State::Working), TextEffect::Highlight);
        assert_eq!(first.effect(State::Waiting), TextEffect::Breathe);
        let next = Motion::at(Duration::from_millis(1800)).with_text(TextEffect::Off, TextEffect::Echo);
        for state in [State::Working, State::Monitoring, State::Error, State::Idle, State::Done] {
            assert_eq!(next.effect(state), TextEffect::Off);
            assert_eq!(next.tint(state, 0, 1, 1), TextTint::default());
        }
        assert_eq!(next.effect(State::Waiting), TextEffect::Echo);
        assert_ne!(next.glyph(), first.glyph());
    }

    #[test]
    fn effects_change_colour_within_bounds_and_sample_relative_positions() {
        for effect in TextEffect::ALL {
            let mut changed = false;
            for step in 0..Motion::CYCLE {
                let frame = Motion::at(Motion::until_next(Duration::ZERO) * u32::from(step)).with_text(effect, effect);
                let tint = frame.tint(State::Working, 4, 2, 10);
                assert_eq!(tint, frame.tint(State::Waiting, 2, 1, 5));
                assert!([tint.accent, tint.secondary, tint.peak].into_iter().all(|x| (0.0..=1.0).contains(&x)));
                changed |= tint != TextTint::default();
                if effect == TextEffect::Breathe {
                    assert_eq!(tint, frame.tint(State::Waiting, 0, 1, 10));
                }
            }
            assert_eq!(changed, effect != TextEffect::Off, "{effect:?}");
        }
    }
}
