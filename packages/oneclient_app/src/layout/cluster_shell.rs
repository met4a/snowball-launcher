use freya::animation::*;
use freya::prelude::*;
use freya::router::*;
use oneclient_common::parse_mc_version;
use oneclient_content::packages::ContentType;
use oneclient_core::clusters::Cluster;

use crate::components::{Button, DynamicArt, Icon, IconType, LaunchButton, TabBar, TabItem};
use crate::hooks::{
    cluster_content_items, query_is_loading, use_bisect, use_cluster, use_cluster_content,
    use_game_snapshot, use_version_metadata,
};
use crate::i18n::t;
use crate::motion::{come_to_rest, slide_in};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::view::app::ExportInstanceModal;
use crate::view::app::cluster::is_litematica;

const HEADER_HEIGHT: f32 = 96.;
const BAR_SPACING: f32 = 16.;
/// Launch button height; the icon buttons beside it are squares of the same size
const ACTION_HEIGHT: f32 = 40.;
const ACTION_ICON_SIZE: f32 = 18.;
/// Every nested element is drawn a level above the one it is in, so the words have to clear the
/// ones the picture is made of
const WORDS_LAYER: i16 = 10;

#[derive(PartialEq, Clone, Copy)]
pub enum ClusterViewShellTab {
    Overview,
    Logs,
    GameLog,
    Screenshots,
    Mods,
    Shaders,
    Textures,
    Worlds,
    DataPacks,
    Litematica,
    Settings,
}

impl ClusterViewShellTab {
    fn label(&self) -> &'static str {
        match self {
            Self::Overview => t("oneclient.layout.cluster.tab.overview"),
            Self::Logs => t("oneclient.layout.cluster.tab.logs"),
            Self::GameLog => t("oneclient.layout.cluster.tab.live_log"),
            Self::Screenshots => t("oneclient.layout.cluster.tab.screenshots"),
            Self::Mods => t("oneclient.layout.cluster.tab.mods"),
            Self::Shaders => t("oneclient.layout.cluster.tab.shaders"),
            Self::Textures => t("oneclient.layout.cluster.tab.textures"),
            Self::Worlds => t("oneclient.layout.cluster.tab.worlds"),
            Self::DataPacks => t("oneclient.layout.cluster.tab.data_packs"),
            Self::Litematica => t("oneclient.layout.cluster.tab.litematica"),
            Self::Settings => t("oneclient.layout.cluster.tab.settings"),
        }
    }

    fn route(&self, cluster_id: i64) -> Option<Route> {
        match self {
            Self::Overview => Some(Route::ClusterOverview { cluster_id }),
            Self::Logs => Some(Route::ClusterLogs { cluster_id }),
            Self::GameLog => Some(Route::ProcessLogs { cluster_id }),
            Self::Screenshots => Some(Route::ClusterScreenshots { cluster_id }),
            Self::Mods => Some(Route::ClusterMods { cluster_id }),
            Self::Shaders => Some(Route::ClusterShaders { cluster_id }),
            Self::Textures => Some(Route::ClusterTextures { cluster_id }),
            Self::Worlds => Some(Route::ClusterWorlds { cluster_id }),
            Self::DataPacks => Some(Route::ClusterDataPacks { cluster_id }),
            Self::Litematica => Some(Route::ClusterLitematica { cluster_id }),
            Self::Settings => Some(Route::ClusterSettings { cluster_id }),
        }
    }

    fn index(self) -> i32 {
        match self {
            Self::Overview => 0,
            Self::Mods => 1,
            Self::Shaders => 2,
            Self::Textures => 3,
            Self::Worlds => 4,
            Self::DataPacks => 5,
            Self::Litematica => 6,
            Self::Screenshots => 7,
            Self::Logs => 8,
            Self::Settings => 9,
            Self::GameLog => 10,
        }
    }
}

const SIDE_PADDING: f32 = crate::theme::PAGE_PADDING_PX;

pub fn cluster_content() -> Rect {
    rect().vertical().width(Size::fill()).height(Size::fill())
}

fn route_cluster(route: &Route) -> Option<(i64, ClusterViewShellTab)> {
    Some(match route {
        Route::ClusterOverview { cluster_id } => (*cluster_id, ClusterViewShellTab::Overview),
        Route::ClusterLogs { cluster_id } => (*cluster_id, ClusterViewShellTab::Logs),
        Route::ProcessLogs { cluster_id } => (*cluster_id, ClusterViewShellTab::GameLog),
        Route::ClusterScreenshots { cluster_id } => (*cluster_id, ClusterViewShellTab::Screenshots),
        Route::ClusterMods { cluster_id } => (*cluster_id, ClusterViewShellTab::Mods),
        Route::ClusterShaders { cluster_id } => (*cluster_id, ClusterViewShellTab::Shaders),
        Route::ClusterTextures { cluster_id } => (*cluster_id, ClusterViewShellTab::Textures),
        Route::ClusterWorlds { cluster_id } => (*cluster_id, ClusterViewShellTab::Worlds),
        Route::ClusterDataPacks { cluster_id } => (*cluster_id, ClusterViewShellTab::DataPacks),
        Route::ClusterLitematica { cluster_id } => (*cluster_id, ClusterViewShellTab::Litematica),
        Route::ClusterSettings { cluster_id } => (*cluster_id, ClusterViewShellTab::Settings),
        _ => return None,
    })
}

#[derive(PartialEq)]
pub struct ClusterShell;

impl Component for ClusterShell {
    fn render(&self) -> impl IntoElement {
        let route = use_route::<Route>();
        let (cluster_id, active_tab) =
            route_cluster(&route).unwrap_or((0, ClusterViewShellTab::Overview));

        let game = use_game_snapshot();
        let cluster = use_cluster(cluster_id);

        let show_game_log = game.is_active(cluster_id);
        let show_datapacks = cluster
            .as_ref()
            .is_none_or(|c| crate::view::app::cluster::supports_datapacks(&c.mc_version));
        let show_mod_tabs = cluster.as_ref().is_none_or(|c| !c.lacks_mod_loader());
        let mods_query = use_cluster_content(cluster_id, ContentType::Mod);
        let show_litematica = is_litematica(&cluster_content_items(&mods_query));
        let bisecting = use_bisect(cluster_id).is_some();
        let mut question_hidden = use_state(|| false);
        let mut sharing = use_state(|| false);
        let open_game_output = use_state(|| false);
        use_hook(move || {
            provide_root_context(crate::view::app::cluster::OpenGameOutput(open_game_output))
        });
        use_side_effect_with_deps(&(cluster_id, show_game_log), move |_: &(i64, bool)| {
            question_hidden.set(false)
        });

        let hidden_tab = (!show_litematica
            && !query_is_loading(&mods_query)
            && active_tab == ClusterViewShellTab::Litematica)
            || !show_mod_tabs
                && matches!(
                    active_tab,
                    ClusterViewShellTab::Mods | ClusterViewShellTab::Shaders
                );
        use_side_effect_with_deps(
            &hidden_tab.then_some(cluster_id),
            move |redirect: &Option<i64>| {
                if let Some(cluster_id) = *redirect {
                    super::replace_route(Route::ClusterOverview { cluster_id });
                }
            },
        );

        // Queried unconditionally the shell can mount before the cluster list settles
        // and a conditional hook would change this component's hook count mid-life
        let parsed = cluster
            .as_ref()
            .and_then(|c| parse_mc_version(&c.mc_version));
        let metadata = use_version_metadata(
            parsed.as_ref().map(|p| p.major),
            parsed.and_then(|p| p.key()),
            cluster.as_ref().map(|c| c.mc_loader),
        );

        let header = cluster.as_ref().map(|cluster| {
            let loader_version = format!("{} {}", cluster.mc_version, cluster.mc_loader);
            let description = cluster.description.clone().filter(|d| !d.trim().is_empty());
            let title = if cluster.has_own_name() {
                cluster.name.clone()
            } else {
                loader_version.clone()
            };
            let subtitle = if cluster.user_created {
                description.unwrap_or(loader_version)
            } else {
                description
                    .or_else(|| metadata.and_then(|m| m.long_description))
                    .unwrap_or_else(|| cluster.name.clone())
            };
            cluster_header(
                title,
                subtitle,
                cluster,
                // The instance's own folder, like the Versions page row button -
                // game_dir() would open the shared group dir for shared clusters
                cluster.dir().ok(),
                sharing,
            )
            .into_element()
        });

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .overflow(Overflow::Clip)
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .padding(Gaps::new(
                        BAR_SPACING,
                        SIDE_PADDING,
                        BAR_SPACING,
                        SIDE_PADDING,
                    ))
                    .spacing(BAR_SPACING)
                    .maybe_child(header)
                    .maybe_child(bisecting.then(|| {
                        crate::view::app::cluster::BisectBanner {
                            cluster_id,
                            question_hidden,
                        }
                        .into_element()
                    }))
                    .child(cluster_tabs(
                        active_tab,
                        cluster_id,
                        show_game_log,
                        show_datapacks,
                        show_mod_tabs,
                        show_litematica,
                    )),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .overflow(Overflow::Clip)
                    .padding(Gaps::new(0., SIDE_PADDING, SIDE_PADDING, SIDE_PADDING))
                    .child(AnimatedRouter::<Route>::new(ClusterContentOutlet)),
            )
            .maybe_child(bisecting.then(|| {
                crate::view::app::cluster::BisectQuestion {
                    cluster_id,
                    hidden: question_hidden,
                }
                .into_element()
            }))
            .maybe_child(cluster.as_ref().filter(|_| *sharing.read()).map(|cluster| {
                ExportInstanceModal::new(cluster_id, cluster.name.clone(), move |()| {
                    sharing.set(false)
                })
                .into_element()
            }))
    }
}

fn tab_dir(from: &Route, to: &Route) -> f32 {
    match (route_cluster(from), route_cluster(to)) {
        (Some((_, a)), Some((_, b))) => (b.index() - a.index()).signum() as f32,
        _ => 0.,
    }
}

#[derive(PartialEq)]
struct ClusterContentOutlet;

impl Component for ClusterContentOutlet {
    fn render(&self) -> impl IntoElement {
        let mut router = use_animated_router::<Route>();

        let anim = use_animation(|_conf| {
            AnimNum::new(0., 1.)
                .time(420)
                .ease(Ease::Out)
                .function(Function::Fn(come_to_rest))
        });
        let mut last_to = use_state(|| None::<Route>);

        let (dir, to, is_transition) = match &*router.read() {
            AnimatedRouterContext::FromTo(from, to) => (tab_dir(from, to), to.clone(), true),
            AnimatedRouterContext::In(to) => (0., to.clone(), false),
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

        const CONTENT_DX: f32 = 44.;
        let p = if anim_finished {
            1.0
        } else {
            anim.get().value()
        };
        let arrived = if dir == 0. { 1. } else { p };

        slide_in(
            rect().width(Size::fill()).height(Size::fill()),
            (dir * CONTENT_DX, 0.),
            arrived,
        )
        .child(Outlet::<Route>::new())
    }
}

fn cluster_header(
    title: String,
    subtitle: String,
    cluster: &Cluster,
    folder: Option<std::path::PathBuf>,
    mut sharing: State<bool>,
) -> impl IntoElement {
    let line = |text: String, size: f32, weight: FontWeight, alpha: u8| {
        label()
            .text(text)
            .font_size(text_size(size))
            .font_weight(weight)
            .max_lines(1)
            .text_overflow(TextOverflow::Ellipsis)
            .color(colors::on_media().with_a(alpha))
    };

    rect()
        .width(Size::fill())
        .height(Size::px(HEADER_HEIGHT))
        .corner_radius(rounded(20.))
        .overflow(Overflow::Clip)
        .child(
            rect()
                .position(Position::new_absolute().top(0.).left(0.))
                .width(Size::fill())
                .height(Size::fill())
                .child(DynamicArt::for_cluster(cluster)),
        )
        .child(
            rect()
                .horizontal()
                .content(Content::Flex)
                .width(Size::fill())
                .height(Size::fill())
                .layer(Layer::Relative(WORDS_LAYER))
                .cross_align(Alignment::Center)
                .spacing(16.)
                .padding(Gaps::new_symmetric(0., 22.))
                .background(
                    LinearGradient::new()
                        .angle(-90.)
                        .stop((Color::from_argb(214, 6, 9, 14), 0.))
                        .stop((Color::from_argb(150, 6, 9, 14), 55.))
                        .stop((Color::from_argb(96, 6, 9, 14), 100.)),
                )
                .child(
                    rect()
                        .vertical()
                        .width(Size::flex(1.0))
                        .spacing(2.)
                        .child(line(title, 26., FontWeight::BOLD, 255))
                        .child(line(subtitle, 13., FontWeight::NORMAL, 214)),
                )
                .child(
                    rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(8.)
                        .maybe_child(folder.map(|folder| {
                            on_glass(
                                IconType::Folder,
                                t("oneclient.components.button.open_folder"),
                                move |_| {
                                    std::fs::create_dir_all(&folder).ok();
                                    crate::platform::open_path(&folder.to_string_lossy());
                                },
                            )
                        }))
                        .child(on_glass(
                            IconType::Share01,
                            t("oneclient.layout.cluster.share"),
                            move |_| sharing.set(true),
                        ))
                        .child(LaunchButton::new(cluster)),
                ),
        )
}

/// A button that stays readable on any picture
fn on_glass(
    icon: IconType,
    tooltip: &'static str,
    on_press: impl Into<EventHandler<Event<PressEventData>>>,
) -> impl IntoElement {
    rect()
        .corner_radius(rounded(10.))
        .background(Color::from_argb(120, 8, 13, 20))
        .child(
            Button::new()
                .ghost()
                .icon()
                .width(Size::px(ACTION_HEIGHT))
                .height(Size::px(ACTION_HEIGHT))
                .tooltip(tooltip)
                .on_press(on_press)
                .child(
                    Icon::new(icon)
                        .size(ACTION_ICON_SIZE)
                        .color(colors::on_media()),
                ),
        )
}

fn cluster_tabs(
    active: ClusterViewShellTab,
    cluster_id: i64,
    show_game_log: bool,
    show_datapacks: bool,
    show_mod_tabs: bool,
    show_litematica: bool,
) -> impl IntoElement {
    let tabs = [
        Some(ClusterViewShellTab::Overview),
        show_mod_tabs.then_some(ClusterViewShellTab::Mods),
        show_mod_tabs.then_some(ClusterViewShellTab::Shaders),
        Some(ClusterViewShellTab::Textures),
        Some(ClusterViewShellTab::Worlds),
        show_datapacks.then_some(ClusterViewShellTab::DataPacks),
        show_litematica.then_some(ClusterViewShellTab::Litematica),
        Some(ClusterViewShellTab::Screenshots),
        Some(ClusterViewShellTab::Logs),
        Some(ClusterViewShellTab::Settings),
        show_game_log.then_some(ClusterViewShellTab::GameLog),
    ];

    let tab_items = tabs.into_iter().flatten().map(|tab| {
        let route = tab.route(cluster_id);
        let mut item = TabItem::new(tab.label(), tab == active);
        if matches!(
            tab,
            ClusterViewShellTab::GameLog | ClusterViewShellTab::Litematica
        ) {
            item = item.accent(colors::brand());
        }
        if let Some(route) = route {
            item = item.on_press(move |_| {
                let _ = RouterContext::get().push(route.clone());
            });
        }
        item
    });

    rect()
        .horizontal()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .child(TabBar::new().width(Size::auto()).tabs(tab_items))
}
