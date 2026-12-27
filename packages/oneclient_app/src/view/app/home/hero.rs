use std::collections::{HashMap, HashSet};

use freya::prelude::*;
use oneclient_common::domain::GameLoader;
use oneclient_content::packages::ContentType;
use oneclient_core::clusters::Cluster;

use super::index::{go, pane, scene_shadow};
use crate::components::{Button, Icon, IconType, LaunchButton};
use crate::hooks::{
    bundle_overrides_map, bundles_with_status_items, cluster_content_items, settled_or_loading,
    use_bundle_overrides, use_bundles_with_status, use_cluster_content, use_cluster_settings,
    use_dispatch, use_game_snapshot,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::last_played_label;
use crate::utils::format_duration;
use crate::view::app::cluster::package_manager::bundle_packages;

/// Room for the scene, with the name and buttons at the bottom of it
const HEIGHT_PX: f32 = 250.;
/// Below this the six facts wrap onto two rows
const ONE_ROW_FROM_PX: f32 = 640.;
const FACTS_ROW_PX: f32 = 38.;
const LARGE_BUTTON_RADIUS_PX: f32 = 10.;

/// The picked instance and everything needed to play it, straight on the scene behind the page
#[derive(PartialEq)]
pub(super) struct HeroCard {
    pub cluster: Cluster,
    pub width: f32,
}

impl Component for HeroCard {
    fn render(&self) -> impl IntoElement {
        let cluster = &self.cluster;
        let id = cluster.id;
        let dispatch = use_dispatch();
        let game = use_game_snapshot();
        let settings = settled_or_loading(&use_cluster_settings(id));
        let mods = use_cluster_content(id, ContentType::Mod);
        let bundles = use_bundles_with_status(id);
        let overrides = use_bundle_overrides(id);
        // Counted like the mods page does, so the ones that come with a version are in it before
        // the first launch downloads them
        let mods = settled_or_loading(&mods).map(|_| {
            bundle_packages(
                cluster_content_items(&mods),
                &bundles_with_status_items(&bundles),
                &bundle_overrides_map(&overrides),
                &HashMap::new(),
                &HashSet::new(),
                ContentType::Mod,
            )
            .iter()
            .filter(|item| item.enabled)
            .count()
        });

        let memory = settings
            .and_then(|profile| profile.mem_max)
            .unwrap_or_else(oneclient_common::default_mem_max);
        let facts: [(&'static str, String); 6] = [
            (
                t("oneclient.app.home.facts.minecraft"),
                cluster.mc_version.clone(),
            ),
            (
                t("oneclient.app.home.facts.loader"),
                cluster.mc_loader.to_string(),
            ),
            (
                t("oneclient.app.home.facts.mods"),
                if cluster.mc_loader == GameLoader::Vanilla {
                    t("oneclient.app.home.facts.none").to_string()
                } else {
                    mods.map(|count| count.to_string()).unwrap_or_default()
                },
            ),
            (
                t("oneclient.app.home.facts.memory"),
                tf(
                    "oneclient.app.home.facts.gigabytes",
                    &[&gigabytes(memory)],
                ),
            ),
            (
                t("oneclient.app.home.facts.last_played"),
                last_played_label(cluster.last_played),
            ),
            (
                t("oneclient.app.home.facts.played"),
                format_duration(cluster.overall_played.as_secs() as i64),
            ),
        ];

        let one_row = self.width >= ONE_ROW_FROM_PX;
        let actions = rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(8.)
            .child(LaunchButton::new(cluster).large())
            .child(on_glass(
                glass_button(t("oneclient.app.home.edit"), IconType::Pencil01)
                    .on_press(move |_| go(Route::ClusterSettings { cluster_id: id })),
            ))
            .child(on_glass(
                glass_button(t("oneclient.app.home.verify"), IconType::ShieldTick)
                    .enabled(!game.is_active(id) && !game.is_launch_pending(id))
                    .on_press(move |_| dispatch.repair_cluster(id)),
            ));

        rect()
            .vertical()
            .width(Size::fill())
            .spacing(20.)
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .height(Size::px(HEIGHT_PX))
                    .main_align(Alignment::End)
                    .spacing(14.)
                    .child(
                        label()
                            .text(cluster.name.clone())
                            .font_size(text_size(44.))
                            .line_height(1.1)
                            .font_weight(FontWeight::BOLD)
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .color(colors::on_media())
                            .text_shadow(scene_shadow()),
                    )
                    .child(actions),
            )
            .child(facts_pane(&facts, one_row))
    }
}

fn gigabytes(megabytes: u32) -> String {
    let gb = f64::from(megabytes) / 1024.;
    if gb.fract() < 0.05 {
        format!("{gb:.0}")
    } else {
        format!("{gb:.1}")
    }
}

fn glass_button(text: &'static str, icon: IconType) -> Button {
    Button::new()
        .ghost()
        .large()
        .padding(Gaps::new_symmetric(11., 16.))
        .font_size(text_size(14.))
        .foreground(colors::on_media())
        .child(Icon::new(icon).size(16.).color(colors::on_media()))
        .text(text)
}

/// The dark pane that keeps a button readable on any scene
fn on_glass(button: Button) -> impl IntoElement {
    rect()
        .corner_radius(rounded(LARGE_BUTTON_RADIUS_PX))
        .background(Color::from_argb(96, 8, 13, 20))
        .backdrop_blur(18.)
        .child(button)
}

fn facts_pane(facts: &[(&'static str, String)], one_row: bool) -> impl IntoElement {
    let row = |facts: &[(&'static str, String)]| {
        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::px(FACTS_ROW_PX))
            .content(Content::Flex)
            .children(facts.iter().map(|(name, value)| {
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .spacing(1.)
                    .child(
                        label()
                            .text(*name)
                            .font_size(text_size(11.5))
                            .max_lines(1)
                            .color(colors::fg_secondary()),
                    )
                    .child(
                        label()
                            .text(value.clone())
                            .font_size(text_size(13.5))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .color(colors::fg_primary()),
                    )
                    .into_element()
            }))
            .into_element()
    };
    pane()
        .vertical()
        .width(Size::fill())
        .spacing(8.)
        .padding(Gaps::new_symmetric(12., 16.))
        .children(if one_row {
            vec![row(facts)]
        } else {
            facts.chunks(3).map(row).collect()
        })
}

#[cfg(test)]
mod tests {
    use super::gigabytes;

    #[test]
    fn memory_reads_as_whole_gigabytes_when_it_is() {
        assert_eq!(gigabytes(4096), "4");
        assert_eq!(gigabytes(3584), "3.5");
    }
}
