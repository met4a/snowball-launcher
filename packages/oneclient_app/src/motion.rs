use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use freya::animation::Ease;
use freya::prelude::*;

use crate::hooks::use_settings_snapshot;

/// Whether the system asks apps to keep still, as of the last time the window came to the front
static SYSTEM_KEEPS_STILL: AtomicBool = AtomicBool::new(false);

#[derive(PartialEq)]
pub struct AnimationClockDriver;

impl Component for AnimationClockDriver {
    fn render(&self) -> impl IntoElement {
        // Read again whenever the window comes to the front, since that is when the system's own
        // setting can have changed
        let _ = Platform::get().current_window().is_app_focused.read();
        SYSTEM_KEEPS_STILL.store(system_keeps_still(), Ordering::Relaxed);

        let enabled = use_animations_enabled();
        let clock = AnimationClock::get();

        use_side_effect_with_deps(&enabled, move |&enabled| {
            if enabled {
                clock.enable();
            } else {
                clock.disable();
            }
        });

        rect().into_element()
    }
}

/// Read from the setting rather than the clock so a component re-renders when the preference is
/// toggled, and so it never reads the one frame of stale speed before the driver above applies it
pub fn use_animations_enabled() -> bool {
    use_settings_snapshot()
        .settings
        .animates(system_motion_is_reduced())
}

/// Whether the system asks apps to reduce motion. The launcher then only animates if someone
/// turned that on in its own settings
pub fn system_motion_is_reduced() -> bool {
    SYSTEM_KEEPS_STILL.load(Ordering::Relaxed)
}

/// "Animation effects" under Accessibility in Windows' settings
#[cfg(windows)]
fn system_keeps_still() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    use windows::core::BOOL;

    let mut animated = BOOL(1);
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut animated).cast()),
            Default::default(),
        )
    };
    read.is_ok() && !animated.as_bool()
}

/// "Reduce motion" under Accessibility in macOS' settings
#[cfg(target_os = "macos")]
fn system_keeps_still() -> bool {
    std::process::Command::new("defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
        .is_ok_and(|output| output.stdout.trim_ascii() == b"1")
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_keeps_still() -> bool {
    false
}

/// A spring described by how it feels: `response` is roughly how many seconds it takes to get
/// there, and `damping` how little it bounces, where 1 never overshoots
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spring {
    response: f32,
    damping: f32,
}

impl Spring {
    /// A key going down and springing back
    pub const PRESS: Self = Self::new(0.24, 0.62);
    /// Something picked up off the page
    pub const LIFT: Self = Self::new(0.36, 0.66);
    /// A value moving to where it belongs without drawing attention
    pub const GLIDE: Self = Self::new(0.6, 1.);

    /// The end of a mark that leads the way to the next item, and the end that comes after it
    pub const REACH: Self = Self::new(0.3, 0.86);
    pub const FOLLOW: Self = Self::new(0.46, 1.);

    const fn new(response: f32, damping: f32) -> Self {
        Self { response, damping }
    }

    /// Where the spring is `seconds` later. Solved rather than stepped, so a slow frame can't make
    /// it blow up
    fn after(self, from: Moving, target: f32, seconds: f32) -> Moving {
        let speed = TAU / self.response;
        let offset = from.value - target;
        let decay = (-self.damping * speed * seconds).exp();

        if self.damping < 1. {
            let swing = speed * (1. - self.damping * self.damping).sqrt();
            let push = (from.velocity + self.damping * speed * offset) / swing;
            let (sin, cos) = (swing * seconds).sin_cos();
            let value = decay * (offset * cos + push * sin);
            Moving {
                value: target + value,
                velocity: decay * swing * (push * cos - offset * sin)
                    - self.damping * speed * value,
            }
        } else {
            let push = from.velocity + speed * offset;
            let value = decay * (offset + push * seconds);
            Moving {
                value: target + value,
                velocity: decay * push - speed * value,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Moving {
    value: f32,
    velocity: f32,
}

impl Moving {
    fn at(value: f32) -> Self {
        Self {
            value,
            velocity: 0.,
        }
    }

    fn has_settled(self, target: f32) -> bool {
        (self.value - target).abs() < 0.001 && self.velocity.abs() < 0.02
    }
}

/// The longest step a spring takes in one frame, so a hitch slows it down instead of skipping it
const LONGEST_FRAME: f32 = 0.05;

/// Follows `target` like something on a spring. Changing the target part way keeps the speed it
/// already has, which a timed animation can't do. Made for values around 0 to 1, to feed effects
/// that only repaint: scale, opacity, shadow and colour
pub fn use_spring(target: f32, spring: Spring) -> f32 {
    use_moving(target, spring, false)
}

/// From 0 to 1, over again each time `what` changes. Something new is already there, at 1
pub fn use_arrival<T: PartialEq + Clone + 'static>(what: &T) -> f32 {
    let animated = use_animations_enabled();
    let mut last = use_state(|| what.clone());
    let changed = *last.peek() != *what;
    if changed {
        last.set(what.clone());
    }
    use_moving(1., Spring::GLIDE, changed && animated)
}

/// Slides what a tab shows in from the side its tab is on, given which tab that is
pub fn use_tab_slide(tab: usize) -> impl FnOnce(Rect) -> Rect {
    const DISTANCE: f32 = 36.;

    let mut last = use_state(|| tab);
    let mut from = use_state(|| 0.);
    if *last.peek() != tab {
        from.set(if tab > *last.peek() {
            DISTANCE
        } else {
            -DISTANCE
        });
        last.set(tab);
    }
    let from = *from.peek();
    let arrived = use_arrival(&tab);
    move |el| slide_in(el, (from, 0.), arrived)
}

fn use_moving(target: f32, spring: Spring, from_zero: bool) -> f32 {
    let mut moving = use_state(|| Moving::at(target));
    let mut goal = use_state(|| target);
    let mut running = use_state(|| false);

    if from_zero {
        moving.set(Moving::at(0.));
    }
    if from_zero || *goal.peek() != target {
        goal.set(target);
        if !*running.peek() {
            running.set(true);
            let ticker = RenderingTicker::get();
            let clock = AnimationClock::get();
            let window = Platform::get().current_window();
            spawn(async move {
                let mut last = Instant::now();
                loop {
                    window.request_redraw();
                    ticker.tick().await;

                    let target = *goal.peek();
                    let next = if clock.speed() > AnimationClock::MAX_SPEED {
                        Moving::at(target)
                    } else {
                        let elapsed = clock.correct_elapsed_duration(last.elapsed());
                        spring.after(
                            *moving.peek(),
                            target,
                            elapsed.as_secs_f32().min(LONGEST_FRAME),
                        )
                    };
                    last = Instant::now();

                    if next.has_settled(target) {
                        moving.set_if_modified(Moving::at(target));
                        break;
                    }
                    moving.set(next);
                }
                running.set(false);
            });
        }
    }

    moving.read().value
}

/// How a spring that never overshoots comes to rest, for an animation that runs once from start
/// to finish
pub fn come_to_rest(progress: f32, _: Ease) -> f32 {
    const SPEED: f32 = 8.;
    let travelled = |at: f32| 1. - (1. + SPEED * at) * (-SPEED * at).exp();
    travelled(progress.clamp(0., 1.)) / travelled(1.)
}

/// Slides something into place from `from` pixels away, fading in on the way. `arrived` runs from 0
/// to 1. Scaling a hair around a point far off moves it without laying anything out again, which
/// matters for a page full of cards
pub fn slide_in(el: Rect, from: (f32, f32), arrived: f32) -> Rect {
    if arrived >= 1. {
        return el;
    }
    el.opacity((arrived * 1.5).min(1.))
        .scale(1. - SLIDE_SHRINK * (1. - arrived))
        .transform_origin(TransformOrigin {
            x: far_point(from.0),
            y: far_point(from.1),
        })
}

const SLIDE_SHRINK: f32 = 0.014;

fn far_point(from: f32) -> OriginValue {
    if from == 0. {
        OriginValue::Fraction(0.5)
    } else {
        // Seen from about the middle of a page
        OriginValue::Pixels(400. + from / SLIDE_SHRINK)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1. / 60.;

    fn run(spring: Spring, mut at: Moving, target: f32, seconds: f32) -> (Moving, f32) {
        let mut furthest = at.value;
        for _ in 0..(seconds / FRAME) as usize {
            at = spring.after(at, target, FRAME);
            furthest = furthest.max(at.value);
        }
        (at, furthest)
    }

    #[test]
    fn springs_come_to_rest_on_their_target() {
        for spring in [
            Spring::PRESS,
            Spring::LIFT,
            Spring::GLIDE,
            Spring::REACH,
            Spring::FOLLOW,
        ] {
            let (end, _) = run(spring, Moving::at(0.), 1., 1.5);
            assert!(end.has_settled(1.), "{spring:?} ended at {end:?}");
        }
    }

    #[test]
    fn a_bounce_goes_past_the_target_a_little_and_a_glide_never_does() {
        let (_, lift) = run(Spring::LIFT, Moving::at(0.), 1., 1.5);
        assert!((1.01..1.15).contains(&lift), "{lift}");
        let (_, glide) = run(Spring::GLIDE, Moving::at(0.), 1., 1.5);
        assert!(glide <= 1.0001, "{glide}");
    }

    #[test]
    fn turning_back_part_way_keeps_the_speed() {
        let (rising, _) = run(Spring::LIFT, Moving::at(0.), 1., 0.08);
        assert!(rising.velocity > 1.);
        let next = Spring::LIFT.after(rising, 0., FRAME);
        assert!(
            next.value > rising.value,
            "it should carry on up before turning"
        );
    }

    #[test]
    fn one_long_step_lands_where_many_short_ones_do() {
        let (short, _) = run(Spring::LIFT, Moving::at(0.), 1., 0.5);
        let long = Spring::LIFT.after(Moving::at(0.), 1., 0.5);
        assert!((short.value - long.value).abs() < 0.001);
    }

    #[test]
    fn the_one_way_curve_starts_and_ends_where_it_should() {
        assert_eq!(come_to_rest(0., Ease::Out), 0.);
        assert_eq!(come_to_rest(1., Ease::Out), 1.);
        assert!(come_to_rest(0.5, Ease::Out) > 0.85);
    }

    #[test]
    fn a_page_starts_as_far_away_as_it_was_told_to() {
        for from in [36., -36.] {
            let OriginValue::Pixels(origin) = far_point(from) else {
                panic!("a point far away");
            };
            let moved = |at: f32| origin + (at - origin) * (1. - SLIDE_SHRINK) - at;
            assert!((moved(400.) - from).abs() < 0.1, "{}", moved(400.));
        }
    }
}
