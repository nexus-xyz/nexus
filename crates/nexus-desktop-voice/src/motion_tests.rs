use super::*;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn the_level_rises_in_60_ms_and_falls_in_220() {
    assert!(close(follow(0., 1., ATTACK_MS), 1. - (-1f32).exp()));
    assert!(close(follow(1., 0., RELEASE_MS), (-1f32).exp()));
}

#[test]
fn a_loud_voice_grows_a_dot_to_at_most_1_7_and_reduced_motion_holds_it() {
    for mode in [Mode::Listen, Mode::Speak] {
        let dot = target(mode, 1, 1., 0., false);
        assert!(close(dot.scale, MAX_SCALE));
        assert!(close(dot.opacity, 1.));
        assert!(target(mode, 0, 1., 0., false).scale < dot.scale, "the dots differ");
        assert_eq!(target(mode, 1, 1., 0., true), Dot::REST);
    }
    assert!(target(Mode::Listen, 1, 5., 0., false).scale <= MAX_SCALE);
}

#[test]
fn thinking_pulses_opacity_only_each_dot_after_the_one_before() {
    let first = target(Mode::Think, 0, 0., 600., false);
    assert!(close(first.scale, 1.));
    assert!(close(first.opacity, 1.), "the pulse's top at half its length");
    let second = target(Mode::Think, 1, 0., 800., false);
    assert!(close(second.opacity, 1.), "the next dot reaches it 0.2 s later");
    assert!(target(Mode::Think, 0, 0., 0., false).opacity < 0.31);
}

#[test]
fn muted_and_trouble_are_still_and_grey() {
    assert_eq!(Mode::of(VoiceState::Speaking, true), Mode::Still);
    for state in [VoiceState::CantHear, VoiceState::PoorConnection] {
        assert_eq!(Mode::of(state, false), Mode::Still);
    }
    assert!(!Mode::Still.live());
    assert_eq!(Mode::of(VoiceState::Interrupted, false), Mode::Listen);
}

#[test]
fn a_change_of_mode_eases_from_where_the_dot_is() {
    let loud = Dot {
        scale: 1.6,
        opacity: 1.,
    };
    let next = step(loud, target(Mode::Still, 0, 0., 0., false), FRAME_MS);
    assert!(next.scale < 1.6 && next.scale > 1.4, "no jump to rest: {}", next.scale);
    assert!(moving(Mode::Still, &[next; 3], false));
    assert!(!moving(Mode::Still, &[Dot::REST; 3], false), "frames stop at rest");
    assert!(!moving(Mode::Speak, &[loud; 3], true));
}
