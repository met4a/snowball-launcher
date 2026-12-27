use freya::animation::*;
use freya::prelude::*;
use freya::router::*;

use super::app_shell::{back_button, navigate_back};
use crate::Route;
use crate::components::row_of;
use crate::hooks::{use_active_cluster_id, use_overlay_claims, use_search_targets};
use crate::keyboard_shortcuts::{AppShortcut, app_shortcut};
use crate::motion::{come_to_rest, slide_in};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Enter {
    None,
    /// Slides into place from this far to the right and down
    From(f32, f32),
}

/// This outlet must stay still for these the shell runs its own content-only
/// transition else the sidebar animates along with the page
fn is_sidebar_route(route: &Route) -> bool {
    matches!(
        route,
        Route::SettingsAppearance {}
            | Route::SettingsThemeEditor { .. }
            | Route::SettingsMinecraft {}
            | Route::SettingsAccounts {}
            | Route::SettingsLauncher {}
            | Route::SettingsJava {}
            | Route::SettingsStorage {}
            | Route::SettingsApis {}
            | Route::SettingsDeveloper {}
            | Route::SettingsChangelog {}
    )
}

fn is_cluster_route(route: &Route) -> bool {
    matches!(
        route,
        Route::ClusterOverview { .. }
            | Route::ClusterLogs { .. }
            | Route::ProcessLogs { .. }
            | Route::ClusterScreenshots { .. }
            | Route::ClusterMods { .. }
            | Route::ClusterShaders { .. }
            | Route::ClusterTextures { .. }
            | Route::ClusterWorlds { .. }
            | Route::ClusterDataPacks { .. }
            | Route::ClusterLitematica { .. }
            | Route::ClusterSettings { .. }
    )
}

/// Checks if it should go back to home or somewhere else
fn escape_exits_section(route: &Route) -> bool {
    is_cluster_route(route) || is_sidebar_route(route)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EscapeAction {
    /// The root screen has nothing above it so Escape must not walk history
    Ignore,
    ExitSection,
    Back,
}

fn escape_action(route: &Route) -> EscapeAction {
    if matches!(route, Route::Home {}) {
        EscapeAction::Ignore
    } else if escape_exits_section(route) {
        EscapeAction::ExitSection
    } else {
        EscapeAction::Back
    }
}

/// Escape belongs to whatever the user is typing in before it belongs to the
/// router so a search field does not throw the page away mid-word
fn is_text_entry(role: AccessibilityRole) -> bool {
    matches!(
        role,
        AccessibilityRole::TextInput
            | AccessibilityRole::MultilineTextInput
            | AccessibilityRole::SearchInput
            | AccessibilityRole::PasswordInput
    )
}

/// Where Ctrl/Cmd+, goes: nowhere while a popup is open or Settings is already showing.
fn settings_shortcut(route: &Route, overlay_open: bool) -> Option<Route> {
    (!overlay_open && !is_sidebar_route(route)).then_some(Route::SettingsLauncher {})
}

#[derive(Clone, Copy)]
pub(crate) struct BackTrail {
    router: RouterContext,
    trail: State<Vec<Route>>,
    going_forward: State<bool>,
    replacing: State<bool>,
}

impl BackTrail {
    pub(crate) fn get() -> Self {
        consume_context()
    }

    pub(crate) fn replace(mut self, route: Route) {
        if self.router.current::<Route>() != route {
            self.replacing.set(true);
            let _ = self.router.replace(route);
        }
    }

    fn go_forward(mut self) {
        if self.router.can_go_forward() {
            self.going_forward.set(true);
            self.router.go_forward();
        }
    }
}

pub(crate) fn use_provide_back_trail() {
    let trail = use_state(Vec::new);
    let going_forward = use_state(|| false);
    let replacing = use_state(|| false);
    use_hook(|| {
        provide_context(BackTrail {
            router: RouterContext::get(),
            trail,
            going_forward,
            replacing,
        })
    });
}

pub(crate) fn replace_route(route: Route) {
    BackTrail::get().replace(route);
}

fn track_back_trail(
    trail: &mut Vec<Route>,
    from: &Route,
    to: &Route,
    can_go_forward: bool,
    went_forward: bool,
) {
    if from == to || (is_sidebar_route(from) && is_sidebar_route(to)) {
        return;
    }
    if !went_forward && can_go_forward && trail.last() == Some(to) {
        trail.pop();
    } else {
        trail.push(from.clone());
    }
}

const SLIDE_PX: f32 = 40.;

/// A page comes from the side of the sidebar its row is on, and one that is opened from another
/// page comes from the right
fn enter_kind(from: &Route, to: &Route, active: Option<i64>) -> Enter {
    if (is_sidebar_route(from) && is_sidebar_route(to))
        || (is_cluster_route(from) && is_cluster_route(to))
        || (matches!(from, Route::Browser { .. }) && matches!(to, Route::Browser { .. }))
    {
        return Enter::None;
    }
    match (row_of(from, active), row_of(to, active)) {
        (Some(from), Some(to)) if from < to => Enter::From(0., SLIDE_PX),
        (Some(from), Some(to)) if from > to => Enter::From(0., -SLIDE_PX),
        _ if is_nested(to) => Enter::From(SLIDE_PX, 0.),
        _ => Enter::From(-SLIDE_PX, 0.),
    }
}

const TOP_STRIP_PX: f32 = 28.;
const TOP_STRIP_NESTED_PX: f32 = 46.;

/// Pages that are not a row in the sidebar get a way back to where they were opened from
fn is_nested(route: &Route) -> bool {
    is_cluster_route(route)
        || matches!(
            route,
            Route::BrowserPackage { .. }
                | Route::Browser {
                    pick_cluster: false,
                    ..
                }
                | Route::Stats {}
                | Route::Debug {}
        )
}

/// The empty strip above a page: it moves the window, and holds the back button
fn top_strip(back_to: Option<&str>) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::px(if back_to.is_some() {
            TOP_STRIP_NESTED_PX
        } else {
            TOP_STRIP_PX
        }))
        .content(Content::Flex)
        .cross_align(Alignment::End)
        .padding(Gaps::new(0., 0., 0., crate::theme::PAGE_PADDING_PX - 8.))
        .maybe_child(back_to.map(|title| back_button(title).into_element()))
        .child(
            rect()
                .window_drag()
                .width(Size::flex(1.0))
                .height(Size::fill()),
        )
}

#[derive(PartialEq)]
pub struct AnimatedAppOutlet;

impl Component for AnimatedAppOutlet {
    fn render(&self) -> impl IntoElement {
        let mut router = use_animated_router::<Route>();

        let route = use_route::<Route>();
        let at_home = matches!(&route, Route::Home {});
        let escape = escape_action(&route);
        let search_targets = use_search_targets();

        let back_trail = use_hook(BackTrail::get);
        let mut last_route = use_state(|| route.clone());

        use_side_effect_with_deps(&route, move |current| {
            let BackTrail {
                router,
                mut trail,
                mut going_forward,
                mut replacing,
            } = back_trail;
            let went_forward = *going_forward.peek();
            let replaced = *replacing.peek();
            if went_forward {
                going_forward.set(false);
            }
            if replaced {
                replacing.set(false);
            } else {
                track_back_trail(
                    &mut trail.write(),
                    &last_route.peek(),
                    current,
                    router.can_go_forward(),
                    went_forward,
                );
            }
            last_route.set(current.clone());
        });

        let back_title = back_trail
            .trail
            .read()
            .last()
            .unwrap_or(&Route::Home {})
            .title();

        let window = Platform::get().current_window();
        let focused_node = window.focused_accessibility_node;
        let focused_id = window.focused_accessibility_id;

        let key_claims = use_overlay_claims();
        let pointer_claims = key_claims.clone();

        let on_global_key = move |e: Event<KeyboardEventData>| {
            if e.code == Code::KeyO
                && e.modifiers
                    .contains(Modifiers::ctrl_or_meta() | Modifiers::SHIFT)
            {
                if let Ok(dir) = oneclient_common::paths::logs_dir() {
                    crate::platform::open_path(&dir.to_string_lossy());
                }
                return;
            }

            match app_shortcut(&e.key, e.code, e.modifiers, Modifiers::ctrl_or_meta()) {
                Some(AppShortcut::OpenSettings) => {
                    if let Some(settings) = settings_shortcut(&route, key_claims.any()) {
                        let _ = RouterContext::get().push(settings);
                    }
                    return;
                }
                Some(AppShortcut::FocusSearch) => {
                    if search_targets.focus(&key_claims) {
                        e.prevent_default();
                    }
                    return;
                }
                None => {}
            }

            if e.key != Key::Named(NamedKey::Escape) || key_claims.any() {
                return;
            }

            if is_text_entry(focused_node.peek().role()) {
                focused_id.peek().request_unfocus();
                return;
            }

            match escape {
                EscapeAction::Ignore => {}
                EscapeAction::ExitSection => {
                    let _ = RouterContext::get().push(Route::Home {});
                }
                EscapeAction::Back => navigate_back(at_home),
            }
        };

        let on_global_pointer = move |e: Event<PointerEventData>| {
            if pointer_claims.any() {
                return;
            }
            match e.button() {
                Some(MouseButton::Back) => navigate_back(at_home),
                Some(MouseButton::Forward) => back_trail.go_forward(),
                _ => {}
            }
        };

        let anim = use_animation(|_conf| {
            AnimNum::new(0., 1.)
                .time(480)
                .ease(Ease::Out)
                .function(Function::Fn(come_to_rest))
        });
        let mut last_to = use_state(|| None::<Route>);
        let active = *use_active_cluster_id().peek();

        let (to, is_transition) = match &*router.read() {
            AnimatedRouterContext::FromTo(_, to) => (to.clone(), true),
            AnimatedRouterContext::In(to) => (to.clone(), false),
        };

        if last_to.peek().as_ref() != Some(&to) {
            last_to.set(Some(to.clone()));
            if is_transition {
                anim.run(AnimDirection::Forward);
            }
        }

        let anim_finished = *anim.has_run_yet().read() && !*anim.is_running().read();

        use_side_effect_with_deps(&anim_finished, move |&finished| {
            if finished {
                Platform::get().current_window().request_redraw();
            }
        });

        if anim_finished && matches!(&*router.peek(), AnimatedRouterContext::FromTo(_, _)) {
            router.write().settle();
        }

        let kind = match &*router.read() {
            AnimatedRouterContext::FromTo(from, to) => enter_kind(from, to, active),
            AnimatedRouterContext::In(_) => Enter::None,
        };

        let nested = is_nested(&to);

        let p = if anim_finished {
            1.0
        } else {
            anim.get().value()
        };

        let (from, arrived) = match kind {
            Enter::None => ((0., 0.), 1.),
            Enter::From(x, y) => ((x, y), p),
        };

        let column = rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .overflow(Overflow::Clip)
            .layer(Layer::Relative(3))
            .child(top_strip(nested.then_some(back_title.as_str())))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .overflow(Overflow::Clip)
                    .child(
                        slide_in(
                            rect().width(Size::fill()).height(Size::fill()),
                            from,
                            arrived,
                        )
                        .child(Outlet::<Route>::new()),
                    ),
            );

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .overflow(Overflow::Clip)
            .on_global_key_down(on_global_key)
            .on_global_pointer_up(on_global_pointer)
            .child(column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_action_per_route() {
        assert_eq!(escape_action(&Route::Home {}), EscapeAction::Ignore);
        assert_eq!(
            escape_action(&Route::ClusterSettings { cluster_id: 1 }),
            EscapeAction::ExitSection
        );
        assert_eq!(
            escape_action(&Route::SettingsJava {}),
            EscapeAction::ExitSection
        );
        assert_eq!(escape_action(&Route::Clusters {}), EscapeAction::Back);
    }

    #[test]
    fn going_back_names_the_page_before_not_the_one_just_left() {
        let home = Route::Home {};
        let overview = Route::ClusterOverview { cluster_id: 1 };
        let mods = Route::ClusterMods { cluster_id: 1 };
        let mut trail = Vec::new();

        track_back_trail(&mut trail, &home, &overview, false, false);
        track_back_trail(&mut trail, &overview, &mods, false, false);
        assert_eq!(trail.last(), Some(&overview));

        track_back_trail(&mut trail, &mods, &overview, true, false);
        assert_eq!(trail.last(), Some(&home));

        track_back_trail(&mut trail, &overview, &mods, false, true);
        assert_eq!(trail.last(), Some(&overview));
    }

    #[test]
    fn going_forward_onto_the_page_before_is_not_going_back() {
        let overview = Route::ClusterOverview { cluster_id: 1 };
        let mods = Route::ClusterMods { cluster_id: 1 };
        let mut trail = vec![overview.clone()];

        track_back_trail(&mut trail, &mods, &overview, true, true);
        assert_eq!(trail, [overview, mods]);
    }

    #[test]
    fn opening_the_previous_tab_is_not_going_back() {
        let overview = Route::ClusterOverview { cluster_id: 1 };
        let mods = Route::ClusterMods { cluster_id: 1 };
        let mut trail = vec![overview.clone()];

        track_back_trail(&mut trail, &mods, &overview, false, false);
        assert_eq!(trail.last(), Some(&mods));
    }

    #[test]
    fn settings_tabs_keep_the_page_settings_was_opened_from() {
        let mut trail = vec![Route::Skins {}];

        track_back_trail(
            &mut trail,
            &Route::SettingsJava {},
            &Route::SettingsLauncher {},
            false,
            false,
        );
        assert_eq!(trail, [Route::Skins {}]);
    }
}
