use freya::prelude::*;
use freya::router::RouterContext;
use oneclient_core::clusters::Cluster;

use super::page::{cluster_caption, picker_caption};
use crate::components::{
    ART_PREVIEW_EDGE, Button, Dropdown, DynamicArt, LaunchButton, dock, sized_open_folder_button,
};
use crate::hooks::use_active_cluster_id;
use crate::i18n::{t, tf};
use crate::motion::use_arrival;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::last_played_label;
use crate::utils::format_duration;

const PICTURE_WIDTH_PX: f32 = 92.;
const BUTTON_PX: f32 = 44.;
const PLAY_WIDTH_PX: f32 = 164.;
/// Below this there is only room for the name and the buttons
const ROOMY_PX: f32 = 820.;
const FACTS_PX: f32 = 1000.;

/// The picked instance, and everything needed to play it
#[derive(PartialEq)]
pub(super) struct InstanceDock {
    pub cluster: Cluster,
    /// The instances behind the same card, with `cluster` among them
    pub siblings: Vec<Cluster>,
    pub selected: State<Option<i64>>,
    pub width: f32,
}

impl Component for InstanceDock {
    fn render(&self) -> impl IntoElement {
        let cluster = &self.cluster;
        let cluster_id = cluster.id;
        let mut active_id = use_active_cluster_id();
        // What it says arrives a moment after the card is picked, so the change is noticed
        let here = use_arrival(&cluster_id);

        let title = if cluster.has_own_name() {
            cluster.name.clone()
        } else {
            tf("oneclient.app.versions.minecraft", &[&cluster.mc_version])
        };
        let about = cluster
            .description
            .clone()
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| cluster_caption(cluster));
        let played = i64::try_from(cluster.overall_played.as_secs()).unwrap_or(i64::MAX);
        let roomy = self.width >= ROOMY_PX;

        dock()
            .child(
                rect()
                    .width(Size::px(PICTURE_WIDTH_PX))
                    .height(Size::fill())
                    .corner_radius(rounded(11.))
                    .overflow(Overflow::Clip)
                    .opacity(here)
                    .scale(0.86 + 0.14 * here)
                    .child(DynamicArt::for_cluster(cluster).max_edge(ART_PREVIEW_EDGE)),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .opacity(here)
                    .child(line(title, 19., colors::fg_strong(), FontWeight::SEMI_BOLD))
                    .child(line(about, 13., colors::fg_secondary(), FontWeight::NORMAL)),
            )
            .maybe_child((self.width >= FACTS_PX).then(|| {
                rect()
                    .horizontal()
                    .spacing(22.)
                    .margin(Gaps::new(0., 8., 0., 0.))
                    .opacity(here)
                    .child(fact(
                        t("oneclient.clusters.page.meta.last_played"),
                        last_played_label(cluster.last_played),
                    ))
                    .child(fact(
                        t("oneclient.clusters.page.meta.playtime"),
                        format_duration(played),
                    ))
            }))
            .maybe_child(
                (self.siblings.len() > 1)
                    .then(|| sibling_menu(cluster, &self.siblings, self.selected, active_id)),
            )
            .maybe_child(cluster.dir().ok().filter(|_| roomy).map(|folder| {
                sized_open_folder_button(folder, 17.)
                    .width(Size::px(BUTTON_PX))
                    .height(Size::px(BUTTON_PX))
            }))
            .child(
                Button::new()
                    .secondary()
                    .large()
                    .height(Size::px(BUTTON_PX))
                    .padding(Gaps::new_symmetric(0., 16.))
                    .font_size(text_size(14.))
                    .on_press(move |_| {
                        active_id.set_if_modified(Some(cluster_id));
                        let _ = RouterContext::get().push(Route::ClusterOverview { cluster_id });
                    })
                    .text(t("oneclient.app.versions.open_instance")),
            )
            .child(
                LaunchButton::new(cluster)
                    .large()
                    .width(Size::px(PLAY_WIDTH_PX)),
            )
    }
}

fn line(text: String, size: f32, color: Color, weight: FontWeight) -> impl IntoElement {
    label()
        .text(text)
        .font_size(text_size(size))
        .font_weight(weight)
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
        .color(color)
}

fn fact(name: &'static str, value: String) -> impl IntoElement {
    rect()
        .vertical()
        .spacing(1.)
        .child(line(
            name.to_string(),
            11.5,
            colors::fg_secondary(),
            FontWeight::NORMAL,
        ))
        .child(line(value, 13., colors::fg_primary(), FontWeight::MEDIUM))
}

/// Switches between the instances behind one card
fn sibling_menu(
    current: &Cluster,
    siblings: &[Cluster],
    mut selected: State<Option<i64>>,
    mut active_id: State<Option<i64>>,
) -> impl IntoElement {
    let others: Vec<&Cluster> = siblings.iter().filter(|c| c.id != current.id).collect();
    let ids: Vec<i64> = others.iter().map(|c| c.id).collect();
    Dropdown::new(
        picker_caption(current),
        others.into_iter().map(picker_caption).collect(),
    )
    .outlined()
    .width(Size::px(170.))
    .height(Size::px(BUTTON_PX))
    .on_select(move |index: usize| {
        if let Some(id) = ids.get(index).copied() {
            selected.set(Some(id));
            active_id.set_if_modified(Some(id));
        }
    })
}
