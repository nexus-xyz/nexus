//! The End call pill's three dots, as plain functions: how each dot moves for the call's state. `dots.rs` draws them on
//! each frame, and the tests run them as they are. Only scale and opacity move.
//!
//! Listening, the dots follow the microphone's level; speaking, the voice's loudness. Both are smoothed with a 60 ms
//! attack and a 220 ms release. Thinking pulses their opacity slowly, a dot 0.2 s after the one before it. Muted, can't
//! hear you and a poor connection hold them still. A change of mode eases from where each dot is, never from zero.

use std::f32::consts::PI;

use super::call::VoiceState;

/// The dots' frame: 60 a second while they follow a voice, so the level reads as live.
pub const FRAME_MS: f32 = 16.;
/// The level's attack and release, in ms.
pub const ATTACK_MS: f32 = 60.;
pub const RELEASE_MS: f32 = 220.;
/// A dot at the loudest is this much larger.
pub const MAX_SCALE: f32 = 1.7;
/// Thinking's pulse, and the delay of each dot after the one before it.
pub const THINK_PULSE_MS: f32 = 1200.;
pub const THINK_STAGGER_MS: f32 = 200.;
/// Each dot's share of the level, so the three do not move as one.
const WEIGHT: [f32; 3] = [0.75, 1., 0.85];

/// How the dots move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// They follow the microphone.
    Listen,
    /// They follow the voice.
    Speak,
    /// They pulse while Nexus thinks or works.
    Think,
    /// Still and grey: muted, can't hear you, a poor connection.
    Still,
}

impl Mode {
    pub fn of(state: VoiceState, muted: bool) -> Mode {
        if muted {
            return Mode::Still;
        }
        match state {
            VoiceState::Listening | VoiceState::Interrupted | VoiceState::NeedsYou => Mode::Listen,
            VoiceState::Speaking => Mode::Speak,
            VoiceState::Ready | VoiceState::Thinking => Mode::Think,
            VoiceState::Muted | VoiceState::CantHear | VoiceState::PoorConnection | VoiceState::Ended => Mode::Still,
        }
    }

    /// The dots wear the live colour; still ones are grey.
    pub fn live(self) -> bool {
        self != Mode::Still
    }
}

/// One dot as drawn: its scale and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub scale: f32,
    pub opacity: f32,
}

impl Dot {
    pub const REST: Dot = Dot { scale: 1., opacity: 1. };
}

/// `value` smoothed toward `target` over `dt` ms: 60 ms on the way up, 220 ms on the way down.
pub fn follow(value: f32, target: f32, dt: f32) -> f32 {
    let tau = if target > value { ATTACK_MS } else { RELEASE_MS };
    value + (target - value) * (1. - (-dt / tau).exp())
}

/// A spoken word's pulse fades, so a voice with no meter still rises and falls with its words.
pub fn fade(level: f32, dt: f32) -> f32 {
    level * (-dt / RELEASE_MS).exp()
}

/// Where dot `k` heads in `mode`, with the voice at `level` (0 to 1) and the clock at `clock` ms. Under reduced motion
/// every dot rests.
pub fn target(mode: Mode, k: usize, level: f32, clock: f32, reduce: bool) -> Dot {
    if reduce {
        return Dot::REST;
    }
    let level = level.clamp(0., 1.) * WEIGHT[k % WEIGHT.len()];
    match mode {
        Mode::Listen | Mode::Speak => Dot {
            scale: 1. + (MAX_SCALE - 1.) * level,
            opacity: 0.45 + 0.55 * level,
        },
        Mode::Think => {
            let phase = (clock - k as f32 * THINK_STAGGER_MS) / THINK_PULSE_MS;
            Dot {
                scale: 1.,
                opacity: 0.3 + 0.7 * (1. - (2. * PI * phase).cos()) / 2.,
            }
        }
        Mode::Still => Dot::REST,
    }
}

/// Dot `dot` one frame of `dt` ms on toward `target`.
pub fn step(dot: Dot, target: Dot, dt: f32) -> Dot {
    Dot {
        scale: follow(dot.scale, target.scale, dt),
        opacity: follow(dot.opacity, target.opacity, dt),
    }
}

/// Whether the dots need more frames: they follow a voice or pulse, or are still easing to rest.
pub fn moving(mode: Mode, dots: &[Dot; 3], reduce: bool) -> bool {
    if reduce {
        return false;
    }
    match mode {
        Mode::Listen | Mode::Speak | Mode::Think => true,
        Mode::Still => dots
            .iter()
            .any(|dot| (dot.scale - 1.).abs() > 1e-3 || (dot.opacity - 1.).abs() > 1e-3),
    }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
