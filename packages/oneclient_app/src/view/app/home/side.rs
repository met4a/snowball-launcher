use freya::prelude::*;
use oneclient_core::clusters::Cluster;

use super::index::{go, pane, pane_title};
use crate::components::{Button, Icon, IconType, ModScanDialog};
use crate::hooks::{settled_or_loading, use_dispatch, use_player_stats};
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, text_size};

/// Between the edge of a row and its words. A row that can be pressed lights up this far around
/// them, and the words still line up with everything else in the card
const INSET_PX: f32 = 8.;

/// Players, shortcuts and versions
#[derive(PartialEq)]
pub(super) struct SideColumn {
    pub cluster: Option<Cluster>,
    /// Set when the column has moved below the rest of the page
    pub wide: bool,
}

impl Component for SideColumn {
    fn render(&self) -> impl IntoElement {
        let mut scanning = use_state(|| false);
        let stats = use_player_stats();
        let cluster = self.cluster.clone();

        let cards = [
            players(settled_or_loading(&stats)).into_element(),
            QuickActions {
                cluster: cluster.clone(),
                scanning,
            }
            .into_element(),
            versions(cluster.as_ref()).into_element(),
        ];

        let column = if self.wide {
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .children(
                    cards
                        .into_iter()
                        .map(|card| rect().width(Size::flex(1.0)).child(card).into_element()),
                )
        } else {
            rect().vertical().width(Size::fill()).children(cards)
        };

        column
            .spacing(16.)
            .maybe_child(cluster.filter(|_| scanning()).map(|cluster| {
                ModScanDialog {
                    cluster_id: cluster.id,
                    name: cluster.name.clone(),
                    on_close: EventHandler::new(move |()| scanning.set(false)),
                }
                .into_element()
            }))
    }
}

fn row(name: &'static str, value: String) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .padding(Gaps::new_symmetric(0., INSET_PX))
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .child(
            label()
                .text(name)
                .width(Size::flex(1.0))
                .font_size(text_size(13.))
                .color(colors::fg_secondary()),
        )
        .child(
            label()
                .text(value)
                .font_size(text_size(13.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_primary()),
        )
}

fn card(title: &'static str) -> Rect {
    pane()
        .vertical()
        .width(Size::fill())
        .padding(Gaps::new(14., 8., 10., 8.))
        .spacing(10.)
        .child(
            rect()
                .padding(Gaps::new(0., INSET_PX, 2., INSET_PX))
                .child(pane_title(title)),
        )
}

fn players(stats: Option<oneclient_core::snowball::PlayerStats>) -> impl IntoElement {
    let count = |of: fn(&oneclient_core::snowball::PlayerStats) -> u64| {
        stats
            .as_ref()
            .map(|stats| of(stats).to_string())
            // Offline, or the terms were declined
            .unwrap_or_else(|| "-".to_string())
    };
    card(t("oneclient.app.home.players.title"))
        .child(row(
            t("oneclient.app.home.players.now"),
            count(|s| s.online),
        ))
        .child(row(
            t("oneclient.app.home.players.today"),
            count(|s| s.today),
        ))
        .child(row(t("oneclient.app.home.players.week"), count(|s| s.week)))
        .child(row(
            t("oneclient.app.home.players.total"),
            count(|s| s.total),
        ))
}

fn versions(cluster: Option<&Cluster>) -> impl IntoElement {
    let loader = cluster.and_then(|cluster| cluster.mc_loader_version.clone());
    card(t("oneclient.app.home.versions.title"))
        .child(row(
            t("oneclient.app.home.versions.launcher"),
            env!("CARGO_PKG_VERSION").to_string(),
        ))
        .maybe_child(
            loader
                .map(|loader| row(t("oneclient.app.home.versions.loader"), loader).into_element()),
        )
        .child(
            action(
                t("oneclient.app.home.versions.whats_new"),
                IconType::Announcement01,
            )
            .on_press(|_| go(Route::SettingsChangelog {})),
        )
}

#[derive(PartialEq)]
struct QuickActions {
    cluster: Option<Cluster>,
    scanning: State<bool>,
}

impl Component for QuickActions {
    fn render(&self) -> impl IntoElement {
        let dispatch = use_dispatch();
        let mut scanning = self.scanning;

        let Some(cluster) = &self.cluster else {
            return card(t("oneclient.app.home.actions.title"))
                .child(
                    action(
                        t("oneclient.app.home.actions.instances"),
                        IconType::LayoutGrid01,
                    )
                    .on_press(|_| go(Route::Clusters {})),
                )
                .into_element();
        };
        let id = cluster.id;
        let modded = !cluster.lacks_mod_loader();
        let folder = cluster.dir().ok();

        card(t("oneclient.app.home.actions.title"))
            .spacing(2.)
            .maybe_child(folder.map(|folder| {
                action(t("oneclient.app.home.actions.folder"), IconType::Folder).on_press(
                    move |_| {
                        std::fs::create_dir_all(&folder).ok();
                        crate::platform::open_path(&folder.to_string_lossy());
                    },
                )
            }))
            .maybe_child(modded.then(|| {
                action(t("oneclient.app.home.actions.mods"), IconType::Cube01)
                    .on_press(move |_| go(Route::ClusterMods { cluster_id: id }))
            }))
            .maybe_child(modded.then(|| {
                action(t("oneclient.app.home.actions.scan"), IconType::ShieldTick)
                    .on_press(move |_| scanning.set(true))
            }))
            .child(
                action(
                    t("oneclient.app.home.actions.updates"),
                    IconType::RefreshCw01,
                )
                .on_press(move |_| dispatch.check_cluster_updates(id)),
            )
            .into_element()
    }
}

fn action(text: &'static str, icon: IconType) -> Button {
    Button::new()
        .ghost()
        .width(Size::fill())
        .height(Size::px(32.))
        .padding(Gaps::new_symmetric(0., INSET_PX))
        .font_size(text_size(13.5))
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .spacing(9.)
                .child(Icon::new(icon).size(15.).color(colors::fg_secondary()))
                .child(label().text(text)),
        )
}
