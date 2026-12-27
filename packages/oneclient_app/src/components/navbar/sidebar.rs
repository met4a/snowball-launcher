use freya::prelude::*;
use freya::router::{RouterContext, use_route};

use crate::Route;
use crate::components::tooltip::{TooltipPlacement, use_tooltip_anchor};
use crate::components::{Avatar, Icon, IconType, Marker, Places, use_places};
use crate::hooks::{
    settled_or_loading, try_default_account, use_active_cluster_id, use_browser_type, use_clusters,
    use_current_account, use_dispatch, use_notifications_snapshot, use_staff_tools,
};
use crate::i18n::t;
use crate::sound::{self, Sound};
use crate::theme::{self, colors, rounded, text_size};
use crate::ui::border_all_color;
use crate::utils::default_cluster;

const SIDEBAR_WIDTH_PX: f32 = 212.;
const RAIL_WIDTH_PX: f32 = 88.;
const COLLAPSE_BELOW_PX: f32 = 1000.;
/// Space between the pane and the edge of the window
const SIDEBAR_INSET_PX: f32 = 10.;
const ROW_HEIGHT_PX: f32 = 34.;
const RAIL_ROW_HEIGHT_PX: f32 = 42.;
/// Below this height the rail closes up, so that the bell still has room under the pages
const SHORT_BELOW_PX: f32 = 700.;
const ROW_RADIUS_PX: f32 = 9.;
const PANE_RADIUS_PX: f32 = 18.;
const PADDING_PX: f32 = 10.;

/// How wide the sidebar draws itself in a window of this width, with the space around it
pub fn sidebar_width(window_width: f32) -> f32 {
    let pane = if is_rail(window_width) {
        RAIL_WIDTH_PX
    } else {
        SIDEBAR_WIDTH_PX
    };
    pane + SIDEBAR_INSET_PX
}

/// The pane the sidebar is drawn on in a window of this size, and how round its corners are
pub(crate) fn sidebar_pane(window: Size2D) -> (Area, f32) {
    let area = Area::new(
        (SIDEBAR_INSET_PX, SIDEBAR_INSET_PX).into(),
        Size2D::new(
            sidebar_width(window.width) - SIDEBAR_INSET_PX,
            window.height - 2. * SIDEBAR_INSET_PX,
        ),
    );
    (area, theme::rounded_px(PANE_RADIUS_PX))
}

/// Where a panel opened from the account row goes
pub fn beside_account_row() -> Position {
    Position::new_global()
        .left(sidebar_width(crate::ui::window_logical_size().width) + 8.)
        .bottom(SIDEBAR_INSET_PX)
}

/// Where a panel opened from the bell goes
pub fn beside_bell() -> Position {
    Position::new_global()
        .left(sidebar_width(crate::ui::window_logical_size().width) + 8.)
        .top(SIDEBAR_INSET_PX)
}

fn is_rail(window_width: f32) -> bool {
    window_width > 0. && window_width < COLLAPSE_BELOW_PX
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Home,
    Versions,
    Instances,
    Mods,
    Browse,
    Skins,
    Chat,
    Admin,
    Java,
    Settings,
}

impl Page {
    const PLAY: [Page; 5] = [
        Page::Home,
        Page::Versions,
        Page::Instances,
        Page::Mods,
        Page::Browse,
    ];
    const YOU: [Page; 3] = [Page::Skins, Page::Chat, Page::Admin];
    const LAUNCHER: [Page; 2] = [Page::Java, Page::Settings];

    /// Every row, from the top down
    fn all() -> impl Iterator<Item = Page> {
        Self::PLAY
            .into_iter()
            .chain(Self::YOU)
            .chain(Self::LAUNCHER)
    }

    fn row(self) -> usize {
        Self::all()
            .position(|page| page == self)
            .unwrap_or_default()
    }

    /// The page a route belongs to. An instance's Mods tab counts as Mods only for the instance
    /// that is picked on Home, since that is the one the Mods row opens
    fn of(route: &Route, active: Option<i64>) -> Option<Self> {
        Some(match route {
            Route::Home {} => Page::Home,
            Route::Versions {} => Page::Versions,
            Route::ClusterMods { cluster_id } if Some(*cluster_id) == active => Page::Mods,
            Route::Clusters {}
            | Route::ClusterOverview { .. }
            | Route::ClusterLogs { .. }
            | Route::ProcessLogs { .. }
            | Route::ClusterScreenshots { .. }
            | Route::ClusterMods { .. }
            | Route::ClusterShaders { .. }
            | Route::ClusterTextures { .. }
            | Route::ClusterWorlds { .. }
            | Route::ClusterDataPacks { .. }
            | Route::ClusterLitematica { .. }
            | Route::ClusterSettings { .. } => Page::Instances,
            Route::Browser { .. } | Route::BrowserPackage { .. } => Page::Browse,
            Route::Skins {} => Page::Skins,
            Route::Chat {} => Page::Chat,
            Route::Admin {} => Page::Admin,
            Route::SettingsJava {} => Page::Java,
            Route::SettingsAppearance {}
            | Route::SettingsThemeEditor { .. }
            | Route::SettingsMinecraft {}
            | Route::SettingsAccounts {}
            | Route::SettingsLauncher {}
            | Route::SettingsStorage {}
            | Route::SettingsApis {}
            | Route::SettingsDeveloper {}
            | Route::SettingsChangelog {} => Page::Settings,
            _ => return None,
        })
    }

    fn icon(self) -> IconType {
        match self {
            Page::Home => IconType::Home01,
            Page::Versions => IconType::LayoutGrid01,
            Page::Instances => IconType::LayersThree01,
            Page::Mods => IconType::Cube01,
            Page::Browse => IconType::SearchMd,
            Page::Skins => IconType::Shirt,
            Page::Chat => IconType::MessageTextSquare01,
            Page::Admin => IconType::ShieldTick,
            Page::Java => IconType::Coffee,
            Page::Settings => IconType::Settings02,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Page::Home => t("oneclient.components.sidebar.home"),
            Page::Versions => t("oneclient.components.sidebar.versions"),
            Page::Instances => t("oneclient.components.sidebar.instances"),
            Page::Mods => t("oneclient.components.sidebar.mods"),
            Page::Browse => t("oneclient.components.sidebar.browse"),
            Page::Skins => t("oneclient.components.sidebar.skins"),
            Page::Chat => t("oneclient.components.sidebar.chat"),
            Page::Admin => t("oneclient.components.sidebar.admin"),
            Page::Java => t("oneclient.components.sidebar.java"),
            Page::Settings => t("oneclient.components.sidebar.settings"),
        }
    }
}

/// Which row of the sidebar a route is under, counted from the top
pub(crate) fn row_of(route: &Route, active: Option<i64>) -> Option<usize> {
    Page::of(route, active).map(Page::row)
}

/// Where Mods and Browse go: the instance picked on Home, or the instance list without one
struct Targets {
    mods: Route,
    browse: Route,
}

fn use_targets() -> Targets {
    let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
    let active = *use_active_cluster_id().read();
    let package_type = use_browser_type().read().clone();

    match default_cluster(clusters, active) {
        Some(cluster) => Targets {
            mods: if cluster.lacks_mod_loader() {
                Route::Clusters {}
            } else {
                Route::ClusterMods {
                    cluster_id: cluster.id,
                }
            },
            browse: Route::Browser {
                cluster_id: cluster.id,
                package_type: crate::view::app::browser::browsable_type(&package_type, &cluster),
                pick_cluster: true,
            },
        },
        None => Targets {
            mods: Route::Clusters {},
            browse: Route::Clusters {},
        },
    }
}

#[derive(PartialEq)]
pub struct Sidebar;

impl Component for Sidebar {
    fn render(&self) -> impl IntoElement {
        let window = *Platform::get().current_window().root_size.read();
        let window_width = window.width;
        let rail = is_rail(window_width);
        let short = rail && window.height < SHORT_BELOW_PX;
        let row_height = if rail && !short {
            RAIL_ROW_HEIGHT_PX
        } else {
            ROW_HEIGHT_PX
        };

        let route = use_route::<Route>();
        let active = *use_active_cluster_id().read();
        let current = Page::of(&route, active);
        let targets = use_targets();
        let places = use_places();
        let staff = *use_staff_tools().read();

        let row = |page: Page| {
            let target = match page {
                Page::Home => Route::Home {},
                Page::Versions => Route::Versions {},
                Page::Instances => Route::Clusters {},
                Page::Mods => targets.mods.clone(),
                Page::Browse => targets.browse.clone(),
                Page::Skins => Route::Skins {},
                Page::Chat => Route::Chat {},
                Page::Admin => Route::Admin {},
                Page::Java => Route::SettingsJava {},
                Page::Settings => Route::SettingsLauncher {},
            };
            SidebarRow {
                page,
                target,
                selected: current == Some(page),
                rail,
                height: row_height,
                places,
            }
            .into_element()
        };
        let group = |pages: &[Page]| {
            rect().vertical().width(Size::fill()).spacing(2.).children(
                pages
                    .iter()
                    .copied()
                    .filter(|page| staff || *page != Page::Admin)
                    .map(&row),
            )
        };

        rect()
            .width(Size::px(sidebar_width(window_width)))
            .height(Size::fill())
            .padding(Gaps::new(
                SIDEBAR_INSET_PX,
                0.,
                SIDEBAR_INSET_PX,
                SIDEBAR_INSET_PX,
            ))
            .layer(Layer::Relative(4))
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .height(Size::fill())
                    .content(Content::Flex)
                    .corner_radius(rounded(PANE_RADIUS_PX))
                    .background(colors::glass())
                    .border(border_all_color(1., colors::glass_rim()))
                    .shadow(Shadow::from((
                        0.,
                        10.,
                        34.,
                        0.,
                        Color::from_argb(70, 0, 0, 0),
                    )))
                    .overflow(Overflow::Clip)
                    .padding(Gaps::new_all(PADDING_PX))
                    .spacing(if short { 8. } else { 14. })
                    .child(top_strip(rail))
                    .child(brand(rail, short))
                    .child(
                        rect()
                            .vertical()
                            .width(Size::fill())
                            .spacing(14.)
                            .child(Marker {
                                places,
                                selected: current.map(Page::row),
                                direction: Direction::Vertical,
                                color: colors::ghost_overlay_hover(),
                                radius: rounded(ROW_RADIUS_PX),
                            })
                            .child(group(&Page::PLAY))
                            .child(group(&Page::YOU))
                            .child(group(&Page::LAUNCHER)),
                    )
                    .child(
                        rect()
                            .window_drag()
                            .width(Size::fill())
                            .height(Size::flex(1.0)),
                    )
                    .maybe_child(rail.then(|| {
                        rect()
                            .width(Size::fill())
                            .cross_align(Alignment::Center)
                            .child(Bell)
                            .into_element()
                    }))
                    .child(AccountRow { rail }),
            )
    }
}

fn top_strip(rail: bool) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::px(28.))
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .child(super::window_controls())
        .maybe(!rail, |el| {
            el.child(
                rect()
                    .window_drag()
                    .width(Size::flex(1.0))
                    .height(Size::fill()),
            )
            .child(Bell)
        })
}

fn brand(rail: bool, short: bool) -> impl IntoElement {
    rect()
        .window_drag()
        .horizontal()
        .width(Size::fill())
        .main_align(if rail {
            Alignment::Center
        } else {
            Alignment::Start
        })
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new(0., 0., 4., if rail { 0. } else { 6. }))
        .child(theme::snowball(if rail && !short { 40. } else { 32. }))
        .maybe(!rail, |el| {
            el.child(theme::wordmark(96., 20., colors::fg_strong()))
        })
}

#[derive(PartialEq)]
struct SidebarRow {
    page: Page,
    target: Route,
    selected: bool,
    rail: bool,
    height: f32,
    places: Places,
}

impl Component for SidebarRow {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let tooltip = use_tooltip_anchor(
            self.rail.then(|| self.page.label().into()),
            TooltipPlacement::Right,
        );

        let selected = self.selected;
        let rail = self.rail;
        let target = self.target.clone();

        let background = if hovering() && !selected {
            colors::ghost_overlay()
        } else {
            Color::TRANSPARENT
        };
        let icon_color = if selected {
            colors::brand()
        } else {
            colors::fg_secondary()
        };
        let text_color = if selected || hovering() {
            colors::fg_strong()
        } else {
            colors::fg_primary()
        };
        let ring = if focus() == Focus::Keyboard {
            colors::brand()
        } else {
            Color::TRANSPARENT
        };

        let row = tooltip.attach(
            rect()
                .horizontal()
                .width(Size::fill())
                .height(Size::px(self.height))
                .main_align(if rail {
                    Alignment::Center
                } else {
                    Alignment::Start
                })
                .cross_align(Alignment::Center)
                .spacing(10.)
                .padding(Gaps::new_symmetric(0., if rail { 0. } else { 9. }))
                .corner_radius(rounded(ROW_RADIUS_PX))
                .background(background)
                .border(border_all_color(1.5, ring).alignment(BorderAlignment::Inner))
                .a11y_id(a11y_id)
                .a11y_focusable(true)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(self.page.label())
                .on_pointer_enter(move |_| {
                    hovering.set(true);
                    sound::play(Sound::Hover);
                })
                .on_pointer_leave(move |_| hovering.set(false))
                .on_press(move |_| {
                    sound::play(Sound::Click);
                    let router = RouterContext::get();
                    if router.current::<Route>() != target {
                        let _ = router.push(target.clone());
                    }
                })
                .child(
                    Icon::new(self.page.icon())
                        .size(if rail { 20. } else { 17. })
                        .color(icon_color),
                )
                .maybe(!rail, |el| {
                    el.child(
                        label()
                            .text(self.page.label())
                            .font_size(text_size(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .max_lines(1)
                            .color(text_color),
                    )
                }),
        );

        // Around the row, since a tooltip takes the row's own size event for itself
        rect()
            .width(Size::fill())
            .on_sized(self.places.item(self.page.row()))
            .child(row)
    }
}

#[derive(PartialEq)]
struct Bell;

impl Component for Bell {
    fn render(&self) -> impl IntoElement {
        let dispatch = use_dispatch();
        let unread = use_notifications_snapshot().unread_count();

        rect().width(Size::auto()).child(
            super::navbar_button(Some(colors::fg_secondary()))
                .width(Size::px(30.))
                .height(Size::px(28.))
                .overflow(Overflow::None)
                .tooltip(t("oneclient.components.navbar.notifications"))
                .on_press(move |_| dispatch.toggle_notification_center())
                .child(bell_icon(unread > 0)),
        )
    }
}

fn bell_icon(unread: bool) -> impl IntoElement {
    rect()
        .width(Size::px(17.))
        .height(Size::px(17.))
        .child(
            Icon::new(IconType::Bell01)
                .size(17.)
                .color(colors::fg_secondary()),
        )
        .maybe_child(unread.then(|| {
            rect()
                .position(Position::new_absolute().top(-2.).right(-2.))
                .width(Size::px(8.))
                .height(Size::px(8.))
                .corner_radius(4.)
                .background(colors::brand())
                .layer(Layer::Relative(3))
                .into_element()
        }))
}

/// Who is signed in. Opens accounts, statistics and the quick switches
#[derive(PartialEq)]
struct AccountRow {
    rail: bool,
}

impl Component for AccountRow {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let a11y_id = use_a11y();
        let dispatch = use_dispatch();
        let account = try_default_account(&use_current_account());

        let rail = self.rail;
        let signed_in = account.is_some();
        let (uuid, name) = match account {
            Some(account) => (account.id.to_string(), account.username),
            None => (
                uuid::Uuid::nil().to_string(),
                t("oneclient.components.sidebar.sign_in").to_string(),
            ),
        };

        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::px(44.))
            .content(Content::Flex)
            .main_align(if rail {
                Alignment::Center
            } else {
                Alignment::Start
            })
            .cross_align(Alignment::Center)
            .spacing(10.)
            .padding(Gaps::new_symmetric(0., if rail { 0. } else { 8. }))
            .corner_radius(rounded(11.))
            .background(if hovering() {
                colors::ghost_overlay_hover()
            } else {
                colors::ghost_overlay()
            })
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(name.clone())
            .on_pointer_enter(move |_| hovering.set(true))
            .on_pointer_leave(move |_| hovering.set(false))
            .on_press(move |_| {
                if signed_in {
                    dispatch.toggle_control_center();
                } else {
                    let _ = RouterContext::get().push(Route::SettingsAccounts {});
                }
            })
            .child(
                Avatar::new(uuid)
                    .size(28.)
                    .width(Size::px(28.))
                    .height(Size::px(28.)),
            )
            .maybe(!rail, |el| {
                el.child(
                    label()
                        .text(name)
                        .width(Size::flex(1.0))
                        .font_size(text_size(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .max_lines(1)
                        .text_overflow(TextOverflow::Ellipsis)
                        .color(colors::fg_primary()),
                )
                .child(
                    Icon::new(IconType::DotsVertical)
                        .size(15.)
                        .color(colors::fg_secondary()),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mods_row_lights_up_only_for_the_instance_it_opens() {
        let mods = Route::ClusterMods { cluster_id: 7 };
        assert_eq!(Page::of(&mods, Some(7)), Some(Page::Mods));
        assert_eq!(Page::of(&mods, Some(1)), Some(Page::Instances));
        assert_eq!(Page::of(&mods, None), Some(Page::Instances));
    }

    #[test]
    fn java_has_its_own_row_and_the_rest_of_settings_shares_one() {
        assert_eq!(Page::of(&Route::SettingsJava {}, None), Some(Page::Java));
        assert_eq!(
            Page::of(&Route::SettingsStorage {}, None),
            Some(Page::Settings)
        );
    }

    #[test]
    fn narrow_windows_get_the_rail() {
        assert!(sidebar_width(800.) < sidebar_width(1200.));
        // Before the first layout the size is unknown
        assert_eq!(sidebar_width(0.), sidebar_width(1200.));
    }
}
