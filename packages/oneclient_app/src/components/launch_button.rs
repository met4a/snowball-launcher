use freya::animation::{
    AnimDirection, AnimNum, Ease, Function, OnChange, OnCreation, OnFinish, use_animation,
    use_animation_with_dependencies,
};
use freya::prelude::*;
use oneclient_core::clusters::Cluster;
use oneclient_core::game::launch_progress_title;
use oneclient_events::LaunchStage;

use super::Button;
use crate::hooks::{use_dispatch, use_game_snapshot, use_launcher, use_notifications_snapshot};
use crate::i18n::t;
use crate::motion::{Spring, come_to_rest, use_animations_enabled, use_spring};
use crate::notifications::InboxEntry;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;
use crate::view::app::{launch_button_state, launch_syncing, use_shared_dir_taken};

const RADIUS_PX: f32 = 10.;

/// Starts an instance, shows how far its launch has got, and stops the game once it runs
#[derive(PartialEq)]
pub struct LaunchButton {
    cluster_id: i64,
    name: String,
    uses_bundles: bool,
    width: Size,
    height: f32,
    font_size: f32,
}

impl LaunchButton {
    pub fn new(cluster: &Cluster) -> Self {
        Self {
            cluster_id: cluster.id,
            name: cluster.name.clone(),
            uses_bundles: cluster.uses_bundles(),
            width: Size::px(170.),
            height: 40.,
            font_size: 14.,
        }
    }

    pub fn width(mut self, width: Size) -> Self {
        self.width = width;
        self
    }

    pub fn large(mut self) -> Self {
        self.height = 44.;
        self.font_size = 15.;
        self
    }
}

impl Component for LaunchButton {
    fn render(&self) -> impl IntoElement {
        let id = self.cluster_id;
        let dispatch = use_dispatch();
        let game = use_game_snapshot();
        let syncing = launch_syncing(&use_launcher(), self.uses_bundles);
        let (folder_taken, tooltip) = use_shared_dir_taken(id);
        let progress = launch_progress(&use_notifications_snapshot().inbox, &self.name);
        let (text, can_launch) = launch_button_state(&game, id, syncing, folder_taken);

        let mut hovering = use_state(|| false);
        let glow = use_spring(if hovering() && can_launch { 1. } else { 0. }, Spring::LIFT);
        // A ring leaves the button when it is pressed
        let ring = use_animation(|_| {
            AnimNum::new(0., 1.)
                .time(620)
                .function(Function::Fn(come_to_rest))
                .ease(Ease::Out)
        });
        let ring_at = if *ring.is_running().read() {
            ring.get().value()
        } else {
            1.
        };

        let face = if game.is_running(id) {
            self.sized(Button::new().danger())
                .on_press(move |_| dispatch.kill_cluster(id))
                .text(t("oneclient.app.home.stop"))
                .into_element()
        } else if game.is_busy(id) || game.is_launch_pending(id) {
            LaunchProgress {
                text,
                done: match game.stage(id) {
                    Some(LaunchStage::Launching) => Some(1.),
                    Some(LaunchStage::Downloading) => progress,
                    _ => None,
                },
                font_size: self.font_size,
            }
            .into_element()
        } else {
            self.sized(Button::new().primary())
                .font_weight(FontWeight::SEMI_BOLD)
                .enabled(can_launch)
                // The launch has a sound of its own
                .silent()
                .map(tooltip.filter(|_| !can_launch), Button::tooltip)
                .on_press(move |_| {
                    if can_launch {
                        ring.run(AnimDirection::Forward);
                        dispatch.launch_cluster(id);
                    }
                })
                .text(text)
                .into_element()
        };

        rect()
            .width(self.width.clone())
            .height(Size::px(self.height))
            .corner_radius(rounded(RADIUS_PX))
            .maybe(glow > 0.005, |el| {
                let strength = (glow * 120.).clamp(0., 255.) as u8;
                el.shadow(Shadow::from((
                    0.,
                    4.,
                    22.,
                    0.,
                    colors::brand().with_a(strength),
                )))
            })
            .on_pointer_enter(move |_| {
                hovering.set(true);
                if can_launch {
                    crate::sound::play(crate::sound::Sound::Hover);
                }
            })
            .on_pointer_leave(move |_| hovering.set(false))
            .maybe(ring_at < 1., |el| {
                el.child(
                    rect()
                        .position(Position::new_absolute().top(0.).left(0.))
                        .width(Size::fill())
                        .height(Size::fill())
                        .interactive(false)
                        .corner_radius(rounded(RADIUS_PX))
                        .border(border_all_color(2., colors::brand()))
                        .opacity((1. - ring_at) * 0.8)
                        .scale((1. + 0.14 * ring_at, 1. + 0.5 * ring_at)),
                )
            })
            .child(face)
    }
}

impl LaunchButton {
    fn sized(&self, button: Button) -> Button {
        button
            .large()
            .width(Size::fill())
            .height(Size::fill())
            .padding(Gaps::new_symmetric(0., 14.))
            .font_size(text_size(self.font_size))
    }
}

/// How much of what a launch has to fetch is there, once that is known
fn launch_progress(inbox: &[InboxEntry], instance: &str) -> Option<f32> {
    let title = launch_progress_title(instance);
    let (done, total) = inbox
        .iter()
        .find(|entry| entry.is_loading && entry.title == title)?
        .progress?;
    (total > 0).then(|| (done as f32 / total as f32).clamp(0., 1.))
}

/// Fills from left to right while light passes over it, so it is clear the launch is alive even
/// when there is nothing to count
#[derive(PartialEq)]
struct LaunchProgress {
    text: &'static str,
    done: Option<f32>,
    font_size: f32,
}

impl Component for LaunchProgress {
    fn render(&self) -> impl IntoElement {
        let filled = use_spring(self.done.unwrap_or(0.), Spring::GLIDE);
        let light = use_animation_with_dependencies(&use_animations_enabled(), |conf, moving| {
            conf.on_change(OnChange::Rerun);
            if *moving {
                conf.on_creation(OnCreation::Run);
                conf.on_finish(OnFinish::restart());
            }
            AnimNum::new(-LIGHT_WIDTH, 1. + LIGHT_WIDTH)
                .time(1500)
                .ease(Ease::InOut)
                .function(Function::Sine)
        });
        let light = light.read().value();

        let text = match self.done {
            Some(done) if done < 1. => format!("{} {:.0}%", self.text, done * 100.),
            _ => self.text.to_string(),
        };
        let layer = || {
            rect()
                .position(Position::new_absolute().top(0.).left(0.))
                .width(Size::fill())
                .height(Size::fill())
                .interactive(false)
        };

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .corner_radius(rounded(RADIUS_PX))
            .overflow(Overflow::Clip)
            .background(Color::from_argb(214, 14, 20, 28))
            .border(
                border_all_color(1., colors::brand().with_a(130)).alignment(BorderAlignment::Inner),
            )
            .a11y_role(AccessibilityRole::ProgressIndicator)
            .a11y_alt(text.clone())
            .child(layer().background(across(fill(filled, colors::brand().with_a(150)))))
            .child(layer().background(across(sheen(light, Color::WHITE, 0.2))))
            .child(
                label()
                    .text(text)
                    .layer(Layer::Relative(2))
                    .font_size(text_size(self.font_size))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .max_lines(1)
                    .color(colors::on_media()),
            )
    }
}

/// How far the light reaches either side of its middle, as a share of the width
const LIGHT_WIDTH: f32 = 0.35;
const LEFT_TO_RIGHT: f32 = -90.;

type Stops = Vec<(Color, f32)>;

/// Painted as gradients rather than as boxes that grow and move, so a launch only repaints the
/// button and never lays anything out again
fn across(stops: Stops) -> LinearGradient {
    stops.into_iter().fold(
        LinearGradient::new().angle(LEFT_TO_RIGHT),
        LinearGradient::stop,
    )
}

/// A colour over the first `share` of the width
fn fill(share: f32, color: Color) -> Stops {
    let edge = share.clamp(0., 1.) * 100.;
    let clear = color.with_a(0);
    let first = if edge > 0. { color } else { clear };
    let last = if edge < 100. { clear } else { color };
    vec![
        (first, 0.),
        (first, edge),
        (last, (edge + 0.5).min(100.)),
        (last, 100.),
    ]
}

/// A band of light with its middle at `at`, which may be past either edge
fn sheen(at: f32, color: Color, strength: f32) -> Stops {
    let lit = |x: f32| {
        let near = (1. - (x - at).abs() / LIGHT_WIDTH).max(0.);
        color.with_a((near * strength * 255.) as u8)
    };
    [0., at - LIGHT_WIDTH, at, at + LIGHT_WIDTH, 1.]
        .map(|x| x.clamp(0., 1.))
        .map(|x| (lit(x), x * 100.))
        .to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alphas(stops: &Stops) -> Vec<u8> {
        stops.iter().map(|(color, _)| color.a()).collect()
    }

    #[test]
    fn the_fill_covers_its_share_and_nothing_else() {
        let color = Color::from_rgb(10, 20, 30);
        assert_eq!(alphas(&fill(0., color)), [0, 0, 0, 0]);
        assert_eq!(alphas(&fill(0.5, color)), [255, 255, 0, 0]);
        assert_eq!(fill(0.5, color)[1].1, 50.);
        assert_eq!(alphas(&fill(1., color)), [255, 255, 255, 255]);
    }

    #[test]
    fn light_past_the_edge_never_leaves_the_button() {
        for at in [-0.35, -0.1, 0.5, 1.1, 1.35] {
            let stops = sheen(at, Color::WHITE, 0.2);
            assert!(stops.is_sorted_by_key(|(_, offset)| *offset), "{stops:?}");
            assert!(
                stops
                    .iter()
                    .all(|(_, offset)| (0. ..=100.).contains(offset))
            );
        }
        assert_eq!(alphas(&sheen(-0.35, Color::WHITE, 0.2)), [0; 5]);
    }
}
