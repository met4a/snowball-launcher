use freya::prelude::*;
use oneclient_core::clusters::Cluster;

use super::activity::ActivityCard;
use super::hero::HeroCard;
use super::side::SideColumn;
use crate::components::{Button, Dropdown, ScrollArea, sidebar_width};
use crate::hooks::{
    settled_or_loading, try_default_account, use_active_cluster_id, use_clusters,
    use_current_account, use_game_snapshot, use_player_stats,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{PAGE_PADDING_PX, colors, rounded, text_size};
use crate::ui::border_all_color;
use crate::utils::sort_clusters_for_home;
use crate::view::app::CreateInstanceModal;

const SIDE_WIDTH_PX: f32 = 264.;
const GAP_PX: f32 = 16.;
/// The two columns need this much room, below it they stack
const TWO_COLUMNS_FROM_PX: f32 = 780.;
const PICKER_WIDTH_PX: f32 = 230.;

/// The pane every Home card sits on. It blurs what is behind it, since that can be the sharp scene
pub(super) fn pane() -> Rect {
    rect()
        .corner_radius(rounded(16.))
        .background(colors::glass())
        .backdrop_blur(24.)
        .border(border_all_color(1., colors::glass_rim()))
}

/// Keeps words that stand straight on the scene apart from it, however bright it is
pub(super) fn scene_shadow() -> TextShadow {
    TextShadow::new(Color::from_argb(150, 4, 8, 14), (0., 1.), 7.)
}

pub(super) fn pane_title(text: &'static str) -> impl IntoElement {
    label()
        .text(text)
        .font_size(text_size(13.5))
        .font_weight(FontWeight::SEMI_BOLD)
        .color(colors::fg_strong())
}

#[derive(PartialEq)]
pub struct Home;

impl Component for Home {
    fn render(&self) -> impl IntoElement {
        let clusters = use_clusters();
        let mut active_id = use_active_cluster_id();
        let account = try_default_account(&use_current_account());
        let game = use_game_snapshot();
        let announcement =
            settled_or_loading(&use_player_stats()).and_then(|stats| stats.announcement);
        let mut creating = use_state(|| false);

        let loaded = settled_or_loading(&clusters);
        let loading = loaded.is_none();
        let sorted = sort_clusters_for_home(loaded.unwrap_or_default());

        if active_id.read().is_none()
            && let Some(first) = sorted.first()
        {
            *active_id.write() = Some(first.id);
        }
        let active = active_id
            .read()
            .and_then(|id| sorted.iter().find(|cluster| cluster.id == id).cloned())
            .or_else(|| sorted.first().cloned());

        let window = Platform::get().current_window().root_size.read().width;
        let room = window - sidebar_width(window) - PAGE_PADDING_PX * 2.;
        let two_columns = window <= 0. || room >= TWO_COLUMNS_FROM_PX;

        let greeting = match &account {
            Some(account) => tf("oneclient.app.home.welcome_back", &[&account.username]),
            None => t("oneclient.app.home.welcome").to_string(),
        };
        let status = match (&active, &account) {
            (_, None) => t("oneclient.app.home.status.signed_out"),
            (Some(cluster), _) if game.is_running(cluster.id) => {
                t("oneclient.app.home.status.running")
            }
            (Some(_), _) => t("oneclient.app.home.status.ready"),
            (None, _) if loading => t("oneclient.app.home.status.loading"),
            (None, _) => t("oneclient.app.home.status.empty"),
        };

        let main = match &active {
            Some(cluster) => rect()
                .vertical()
                .width(Size::fill())
                .spacing(GAP_PX)
                .child(
                    HeroCard {
                        cluster: cluster.clone(),
                        width: if two_columns {
                            room - SIDE_WIDTH_PX - GAP_PX
                        } else {
                            room
                        },
                    }
                    .into_element(),
                )
                .child(ActivityCard {
                    cluster_id: cluster.id,
                })
                .into_element(),
            None if loading => rect().into_element(),
            None => empty_card(creating).into_element(),
        };

        let side = SideColumn {
            cluster: active.clone(),
            wide: !two_columns,
        };
        let body = if two_columns {
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(GAP_PX)
                .child(rect().width(Size::flex(1.0)).child(main))
                .child(rect().width(Size::px(SIDE_WIDTH_PX)).child(side))
        } else {
            rect()
                .vertical()
                .width(Size::fill())
                .spacing(GAP_PX)
                .child(main)
                .child(side)
        };

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(
                ScrollArea::new()
                    .padding(Gaps::new(
                        6.,
                        PAGE_PADDING_PX,
                        PAGE_PADDING_PX,
                        PAGE_PADDING_PX,
                    ))
                    .spacing(18.)
                    .child(
                        rect()
                            .horizontal()
                            .width(Size::fill())
                            .content(Content::Flex)
                            .cross_align(Alignment::Center)
                            .spacing(GAP_PX)
                            .child(
                                rect()
                                    .vertical()
                                    .width(Size::flex(1.0))
                                    .spacing(2.)
                                    .child(
                                        label()
                                            .text(greeting)
                                            .font_size(text_size(26.))
                                            .font_weight(FontWeight::BOLD)
                                            .max_lines(1)
                                            .text_overflow(TextOverflow::Ellipsis)
                                            .color(colors::on_media())
                                            .text_shadow(scene_shadow()),
                                    )
                                    .child(
                                        label()
                                            .text(status)
                                            .font_size(text_size(14.))
                                            .color(colors::on_media().with_a(225))
                                            .text_shadow(scene_shadow()),
                                    ),
                            )
                            .maybe_child((sorted.len() > 1).then(|| {
                                instance_picker(&sorted, active.as_ref(), move |id| {
                                    active_id.set(Some(id));
                                })
                                .into_element()
                            })),
                    )
                    .append_children(announcement.map(|text| announcement_bar(text).into_element()))
                    .child(body),
            )
            .maybe_child(
                creating().then(|| {
                    CreateInstanceModal::new(move |()| creating.set(false)).into_element()
                }),
            )
    }
}

fn instance_picker(
    clusters: &[Cluster],
    active: Option<&Cluster>,
    mut on_pick: impl FnMut(i64) + 'static,
) -> impl IntoElement {
    let ids: Vec<i64> = clusters.iter().map(|cluster| cluster.id).collect();
    let names: Vec<String> = clusters
        .iter()
        .map(|cluster| cluster.name.clone())
        .collect();
    let picker = Dropdown::new(
        active
            .map(|cluster| cluster.name.clone())
            .unwrap_or_default(),
        names,
    )
    .outlined()
    .width(Size::px(PICKER_WIDTH_PX))
    .on_select(move |index: usize| {
        if let Some(id) = ids.get(index) {
            crate::sound::play(crate::sound::Sound::Switch);
            on_pick(*id);
        }
    });

    rect()
        .corner_radius(rounded(8.))
        .background(colors::glass())
        .backdrop_blur(24.)
        .child(picker)
}

/// A message from the Snowball team, shown to everyone
fn announcement_bar(text: String) -> impl IntoElement {
    pane()
        .horizontal()
        .width(Size::fill())
        .padding(Gaps::new_symmetric(12., 16.))
        .child(
            label()
                .text(text)
                .font_size(text_size(13.5))
                .color(colors::fg_primary()),
        )
}

fn empty_card(mut creating: State<bool>) -> impl IntoElement {
    pane()
        .vertical()
        .width(Size::fill())
        .padding(Gaps::new_all(28.))
        .spacing(16.)
        .child(
            label()
                .text(t("oneclient.app.home.empty.body"))
                .font_size(text_size(15.))
                .color(colors::fg_primary()),
        )
        .child(
            Button::new()
                .primary()
                .large()
                .on_press(move |_| creating.set(true))
                .text(t("oneclient.app.home.empty.create")),
        )
}

pub(super) fn go(route: Route) {
    let _ = freya::router::RouterContext::get().push(route);
}
