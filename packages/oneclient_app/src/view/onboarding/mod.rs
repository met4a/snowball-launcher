mod account;
mod bundle_picker;
mod bundles;
mod location;
mod migration;
mod preferences;
mod selection;
mod summary;
mod terms;
#[cfg(test)]
pub(crate) mod test_support;
mod welcome;

pub(crate) use selection::{
    UNCREATED_CLUSTER, bundle_plan, bundle_taken, default_selection, is_default_bundle,
    is_default_file, pkg_key, set_archive_selected,
};

pub use account::OnboardingAccount;
pub use bundle_picker::OnboardingBundlePicker;
pub use bundles::OnboardingBundles;
pub(crate) use bundles::{offers_extras, use_offers_extras};
pub use location::OnboardingLocation;
pub use migration::OnboardingMigration;
pub(crate) use migration::matching_new_cluster_id;
pub use preferences::OnboardingPreferences;
pub use summary::OnboardingSummary;
pub use terms::OnboardingTerms;
pub use welcome::OnboardingWelcome;

use std::sync::atomic::{AtomicUsize, Ordering};

use freya::animation::*;
use freya::prelude::*;
use freya::router::{RouterContext, use_route};

use crate::Route;
use crate::components::{Button, Icon, IconType, ScrollArea};
use crate::hooks::{
    has_migration_data, use_migration, use_onboarding_selection, use_settings_snapshot,
};
use crate::i18n::t;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{border_all_color, entrance_motion_layer};

pub fn onboarding_total(has_migration: bool, picks_location: bool, has_extras: bool) -> usize {
    6 + usize::from(has_migration) + usize::from(picks_location) + usize::from(has_extras)
}

pub fn onboarding_step_index(
    route: &Route,
    has_migration: bool,
    picks_location: bool,
    has_extras: bool,
) -> usize {
    let location = usize::from(picks_location);
    let shift = location + usize::from(has_migration);
    let extras = usize::from(has_extras);

    match route {
        Route::OnboardingWelcome {} => 0,
        Route::OnboardingLocation {} => 1,
        Route::OnboardingTerms {} => 1 + location,
        Route::OnboardingMigration {} => 2 + location,
        Route::OnboardingAccount {} => 2 + shift,
        Route::OnboardingBundlePicker {} => 3 + shift,
        Route::OnboardingBundles {} => 4 + shift,
        Route::OnboardingPreferences {} => 4 + shift + extras,
        Route::OnboardingSummary {} => 5 + shift + extras,
        _ => 0,
    }
}

static LAST_STEP: AtomicUsize = AtomicUsize::new(0);

const SLIDE_DISTANCE: f32 = 44.;

pub(crate) fn onboarding_slide(content: impl IntoElement) -> impl IntoElement {
    let route = use_route::<Route>();
    let migration_query = use_migration();
    let selection = use_onboarding_selection();
    let step = onboarding_step_index(
        &route,
        has_migration_data(&migration_query),
        *selection.picks_location.read(),
        use_offers_extras(),
    );
    let reduce_motion = selection.reduce_motion;

    let direction = use_hook(|| {
        let prev = LAST_STEP.swap(step, Ordering::Relaxed);
        if step >= prev { 1.0_f32 } else { -1.0 }
    });

    let anim = use_animation(|conf| {
        conf.on_creation(OnCreation::Run);
        AnimNum::new(0., 1.)
            .time(320)
            .ease(Ease::Out)
            .function(Function::Cubic)
    });

    let anim_finished = *anim.has_run_yet().read() && !*anim.is_running().read();
    let motion = !*reduce_motion.read();

    use_side_effect_with_deps(&anim_finished, move |&finished| {
        if finished {
            Platform::get().current_window().request_redraw();
        }
    });

    let p = if anim_finished {
        1.0
    } else {
        anim.get().value()
    };
    let slide_x = if motion {
        direction * (1. - p) * SLIDE_DISTANCE
    } else {
        0.
    };
    let opacity = if motion && !anim_finished { p } else { 1. };

    rect()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .child(entrance_motion_layer(slide_x, 0., opacity, content))
        .into_element()
}

const CARD_WIDTH_PX: f32 = 900.;
const CARD_HEIGHT_PX: f32 = 640.;
/// How wide a step made of a few lines gets inside the card
const COLUMN_WIDTH_PX: f32 = 600.;
const CARD_PADDING_PX: f32 = 28.;
const NARROW_WINDOW_PX: f32 = 900.;
const SHORT_WINDOW_PX: f32 = 720.;

/// Narrow or short windows, where steps tighten up to keep their choices on screen
pub(crate) fn onboarding_dense() -> bool {
    let size = *Platform::get().current_window().root_size.read();
    is_dense(size.width, size.height)
}

fn is_dense(width: f32, height: f32) -> bool {
    width < NARROW_WINDOW_PX || height < SHORT_WINDOW_PX
}

/// What a step shows between its heading and its buttons
pub(crate) enum StepBody {
    /// A column of lines, which scrolls where it doesn't fit
    Column(Element),
    /// One thing in the middle
    Middle(Element),
    /// Takes all the room there is and scrolls by itself
    Full(Element),
}

pub(crate) struct Step {
    pub icon: IconType,
    pub title: String,
    pub subtitle: String,
    pub body: StepBody,
    pub foot: Element,
}

/// Every step is a page of the same card, so only what is on it moves from one to the next
pub(crate) fn onboarding_step(step: Step) -> Element {
    let Step {
        icon,
        title,
        subtitle,
        body,
        foot,
    } = step;
    // A full page needs its height more than a big heading
    let small_heading = onboarding_dense() || matches!(body, StepBody::Full(_));

    let body = match body {
        StepBody::Column(column) => ScrollArea::new()
            .width(Size::fill())
            .height(Size::flex(1.0))
            .child(
                rect()
                    .width(Size::fill())
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new(4., CARD_PADDING_PX, 16., CARD_PADDING_PX))
                    .child(
                        rect()
                            .width(Size::fill())
                            .max_width(Size::px(COLUMN_WIDTH_PX))
                            .child(column),
                    ),
            )
            .into_element(),
        StepBody::Middle(body) => rect()
            .width(Size::fill())
            .height(Size::flex(1.0))
            .center()
            // The middle of what is seen, which starts further up than the middle of the room
            .padding(Gaps::new(0., CARD_PADDING_PX, 60., CARD_PADDING_PX))
            .child(body)
            .into_element(),
        StepBody::Full(body) => rect()
            .vertical()
            .width(Size::fill())
            .height(Size::flex(1.0))
            .content(Content::Flex)
            .padding(Gaps::new(0., CARD_PADDING_PX, 4., CARD_PADDING_PX))
            .child(body)
            .into_element(),
    };

    rect()
        .width(Size::fill())
        .height(Size::fill())
        .center()
        .padding(Gaps::new(0., 24., 28., 24.))
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::fill())
                .max_width(Size::px(CARD_WIDTH_PX))
                .max_height(Size::px(CARD_HEIGHT_PX))
                .content(Content::Flex)
                .overflow(Overflow::Clip)
                .corner_radius(rounded(24.))
                .background(colors::page_elevated())
                .border(border_all_color(1., colors::glass_rim()))
                .shadow(Shadow::from((
                    0.,
                    16.,
                    48.,
                    0.,
                    Color::from_argb(80, 0, 0, 0),
                )))
                .child(onboarding_slide(
                    rect()
                        .vertical()
                        .width(Size::fill())
                        .height(Size::fill())
                        .content(Content::Flex)
                        .child(heading(icon, title, subtitle, small_heading))
                        .child(body),
                ))
                .child(foot),
        )
        .into_element()
}

fn heading(icon: IconType, title: String, subtitle: String, small: bool) -> Element {
    let title = label()
        .text(title)
        .font_size(text_size(if small { 22. } else { 27. }))
        .font_weight(FontWeight::BOLD)
        .color(colors::fg_strong());
    let subtitle = label()
        .text(subtitle)
        .font_size(text_size(if small { 13.5 } else { 15. }))
        .line_height(1.35)
        .color(colors::fg_secondary());
    let icon = Icon::new(icon)
        .size(if small { 46. } else { 84. })
        .color(colors::fg_strong());

    if small {
        return rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(14.)
            .padding(Gaps::new(20., CARD_PADDING_PX, 16., CARD_PADDING_PX))
            .child(icon)
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .spacing(1.)
                    .child(title)
                    .child(subtitle),
            )
            .into_element();
    }

    rect()
        .vertical()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .spacing(5.)
        .padding(Gaps::new(26., CARD_PADDING_PX, 20., CARD_PADDING_PX))
        .child(rect().padding(Gaps::new(0., 0., 7., 0.)).child(icon))
        // A centred text needs all the width, or it is moved over twice
        .child(title.width(Size::fill()).text_align(TextAlign::Center))
        .child(subtitle.width(Size::fill()).text_align(TextAlign::Center))
        .into_element()
}

pub(crate) fn onboarding_nav(back: Option<Route>, next: Route, next_enabled: bool) -> Element {
    onboarding_nav_action(back, t("oneclient.common.next"), next_enabled, move |()| {
        let _ = RouterContext::get().replace(next.clone());
    })
}

pub(crate) fn onboarding_nav_action(
    back: Option<Route>,
    next_label: &str,
    next_enabled: bool,
    mut on_next: impl FnMut(()) + 'static,
) -> Element {
    onboarding_foot(
        back.map(|route| back_button(route, true)),
        Button::new()
            .primary()
            .width(Size::px(132.))
            .enabled(next_enabled)
            .on_press(move |_| on_next(()))
            .text(next_label.to_string())
            .into_element(),
    )
}

pub(crate) fn back_button(route: Route, enabled: bool) -> Element {
    Button::new()
        .ghost()
        .enabled(enabled)
        .on_press(move |_| {
            let _ = RouterContext::get().replace(route.clone());
        })
        .child(Icon::new(IconType::ArrowLeft).size(16.))
        .text(t("oneclient.common.back"))
        .into_element()
}

/// The row along the bottom of the card: the way back, how far the setup is, and the way on
pub(crate) fn onboarding_foot(left: Option<Element>, right: Element) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .padding(Gaps::new(12., 20., 18., 20.))
        .child(rect().width(Size::flex(1.0)).maybe_child(left))
        .child(StepDots)
        .child(
            rect()
                .width(Size::flex(1.0))
                .cross_align(Alignment::End)
                .child(right),
        )
        .into_element()
}

#[derive(PartialEq)]
struct StepDots;

impl Component for StepDots {
    fn render(&self) -> impl IntoElement {
        let route = use_route::<Route>();
        let migration_query = use_migration();
        let selection = use_onboarding_selection();
        let has_extras = use_offers_extras();
        let has_migration = has_migration_data(&migration_query);
        let picks_location = *selection.picks_location.read();

        // New terms are shown on their own later on, which is not a step of anything
        let on_its_own = use_settings_snapshot().settings.seen_onboarding
            && matches!(route, Route::OnboardingTerms {});
        if on_its_own {
            return rect();
        }

        let total = onboarding_total(has_migration, picks_location, has_extras);
        let current = onboarding_step_index(&route, has_migration, picks_location, has_extras);

        rect()
            .horizontal()
            .spacing(7.)
            .children((0..total).map(|step| {
                rect()
                    .width(Size::px(if step == current { 20. } else { 7. }))
                    .height(Size::px(7.))
                    .corner_radius(rounded(4.))
                    .background(if step == current {
                        colors::brand()
                    } else {
                        colors::fg_secondary().with_a(if step < current { 170 } else { 70 })
                    })
                    .into_element()
            }))
    }
}

pub(crate) fn choice_row(
    title: &str,
    subtitle: &str,
    active: bool,
    mut on_press: impl FnMut(()) + 'static,
) -> Element {
    let (background, border) = choice_colors(active);

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(12.)
        .padding(Gaps::new_symmetric(12., 14.))
        .corner_radius(rounded(13.))
        .background(background)
        .border(border_all_color(1., border))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(2.)
                .child(
                    label()
                        .text(title.to_string())
                        .font_size(text_size(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_primary()),
                )
                .maybe_child((!subtitle.is_empty()).then(|| {
                    label()
                        .text(subtitle.to_string())
                        .font_size(text_size(12.))
                        .color(colors::fg_secondary())
                        .into_element()
                })),
        )
        .maybe_child(active.then(choice_mark))
        .into_element()
}

/// The background and the border of something to pick
pub(crate) fn choice_colors(active: bool) -> (Color, Color) {
    if active {
        (colors::brand().with_a(36), colors::brand())
    } else {
        (colors::component_bg(), colors::component_border())
    }
}

pub(crate) fn choice_mark() -> Element {
    rect()
        .width(Size::px(20.))
        .height(Size::px(20.))
        .center()
        .corner_radius(rounded(10.))
        .background(colors::brand())
        .child(
            Icon::new(IconType::Check)
                .size(13.)
                .color(colors::on_brand()),
        )
        .into_element()
}

pub(crate) fn version_chip(
    text: &str,
    active: bool,
    on_press: impl FnMut(()) + 'static,
) -> Element {
    let mut on_press = on_press;
    let (bg, border, fg) = if active {
        (
            colors::brand().with_a(38),
            colors::brand(),
            colors::fg_primary(),
        )
    } else {
        (
            Color::TRANSPARENT,
            colors::component_border(),
            colors::fg_secondary(),
        )
    };

    rect()
        .horizontal()
        .height(Size::px(32.))
        .center()
        .padding(Gaps::new_symmetric(0., 14.))
        .corner_radius(rounded(999.))
        .background(bg)
        .border(border_all_color(1.5, border))
        .a11y_role(AccessibilityRole::Button)
        .cursor(CursorIcon::Pointer)
        .on_press(move |_| on_press(()))
        .child(
            label()
                .text(text.to_string())
                .font_size(text_size(13.))
                .font_weight(FontWeight::MEDIUM)
                .color(fg),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_tighten_up_in_narrow_and_in_short_windows() {
        assert!(is_dense(1240., 600.));
        assert!(is_dense(820., 900.));
        assert!(!is_dense(1240., 900.));
    }

    fn flow(has_migration: bool, picks_location: bool, has_extras: bool) -> Vec<Route> {
        let mut routes = vec![Route::OnboardingWelcome {}];

        if picks_location {
            routes.push(Route::OnboardingLocation {});
        }

        routes.push(Route::OnboardingTerms {});

        if has_migration {
            routes.push(Route::OnboardingMigration {});
        }

        routes.extend([
            Route::OnboardingAccount {},
            Route::OnboardingBundlePicker {},
        ]);

        if has_extras {
            routes.push(Route::OnboardingBundles {});
        }

        routes.extend([Route::OnboardingPreferences {}, Route::OnboardingSummary {}]);

        routes
    }

    #[test]
    fn every_run_numbers_its_steps_one_after_another() {
        for (has_migration, picks_location, has_extras) in
            (0..8).map(|run| (run & 1 != 0, run & 2 != 0, run & 4 != 0))
        {
            let run = format!(
                "(migration: {has_migration}, folder: {picks_location}, extras: {has_extras})"
            );
            let routes = flow(has_migration, picks_location, has_extras);
            let total = onboarding_total(has_migration, picks_location, has_extras);

            assert_eq!(
                routes.len(),
                total,
                "the bar is drawn out of {total} but the run has {} steps {run}",
                routes.len()
            );

            for (position, route) in routes.iter().enumerate() {
                assert_eq!(
                    onboarding_step_index(route, has_migration, picks_location, has_extras),
                    position,
                    "{route:?} is numbered off its place in the run {run}"
                );
            }
        }
    }
}
