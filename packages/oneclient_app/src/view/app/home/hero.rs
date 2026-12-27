use freya::prelude::*;
use oneclient_common::domain::GameLoader;
use oneclient_content::packages::ContentType;
use oneclient_core::clusters::Cluster;

use super::index::go;
use crate::components::{Button, DynamicArt, Icon, IconType, ART_PREVIEW_EDGE};
use crate::hooks::{
    cluster_content_items, settled_or_loading, use_cluster_content, use_cluster_settings,
    use_clusters, use_dispatch, use_game_snapshot, use_launcher,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{border_all_color, last_played_label};
use crate::utils::format_duration;
use crate::view::app::{folder_in_use, launch_button_state, launch_syncing};

const HEIGHT_PX: f32 = 326.;
const ART_EDGE: u32 = 1600;
/// Below this the six facts wrap onto two rows
const ONE_ROW_FROM_PX: f32 = 640.;
const FACTS_ROW_PX: f32 = 38.;
const LARGE_BUTTON_RADIUS_PX: f32 = 10.;

/// The picked instance: its scene, and everything needed to play it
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
        let launcher = use_launcher();
        let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
        let settings = settled_or_loading(&use_cluster_settings(id));
        let mods = use_cluster_content(id, ContentType::Mod);
        let mods = settled_or_loading(&mods).map(|_| {
            cluster_content_items(&mods)
                .iter()
                .filter(|item| item.enabled)
                .count()
        });

        let syncing = launch_syncing(&launcher, cluster.uses_bundles());
        let (shared_dir_taken, tooltip) = folder_in_use(&game, &clusters, id);
        let (play, can_play) = launch_button_state(&game, id, syncing, shared_dir_taken);
        let running = game.is_running(id);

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
            .child(if running {
                Button::new()
                    .danger()
                    .large()
                    .padding(Gaps::new_symmetric(11., 30.))
                    .font_size(text_size(15.))
                    .on_press({
                        let dispatch = dispatch.clone();
                        move |_| dispatch.kill_cluster(id)
                    })
                    .text(t("oneclient.app.home.stop"))
            } else {
                Button::new()
                    .primary()
                    .large()
                    .padding(Gaps::new_symmetric(11., 36.))
                    .font_size(text_size(15.))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .enabled(can_play)
                    .map(tooltip.filter(|_| !can_play), Button::tooltip)
                    .on_press({
                        let dispatch = dispatch.clone();
                        move |_| {
                            if can_play {
                                dispatch.launch_cluster(id);
                            }
                        }
                    })
                    .text(play)
            })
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
            .width(Size::fill())
            .height(Size::px(HEIGHT_PX))
            .corner_radius(rounded(18.))
            .overflow(Overflow::Clip)
            .border(border_all_color(1., colors::glass_rim()))
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(
                        DynamicArt::for_cluster(cluster)
                            .max_edge(ART_EDGE)
                            .preview_edge(ART_PREVIEW_EDGE),
                    ),
            )
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .background(
                        LinearGradient::new()
                            .stop((Color::from_argb(10, 4, 8, 14), 20.))
                            .stop((Color::from_argb(150, 4, 8, 14), 100.)),
                    ),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .height(Size::fill())
                    .main_align(Alignment::End)
                    .layer(Layer::Relative(2))
                    .child(
                        rect()
                            .vertical()
                            .width(Size::fill())
                            .padding(Gaps::new(0., 22., 18., 22.))
                            .spacing(14.)
                            .child(
                                label()
                                    .text(cluster.name.clone())
                                    .font_size(text_size(38.))
                                    .line_height(1.1)
                                    .font_weight(FontWeight::BOLD)
                                    .max_lines(1)
                                    .text_overflow(TextOverflow::Ellipsis)
                                    .color(colors::on_media()),
                            )
                            .child(actions),
                    )
                    .child(facts_strip(&facts, one_row)),
            )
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

fn facts_strip(facts: &[(&'static str, String)], one_row: bool) -> impl IntoElement {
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
                            .color(colors::on_media().with_a(170)),
                    )
                    .child(
                        label()
                            .text(value.clone())
                            .font_size(text_size(13.5))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .color(colors::on_media()),
                    )
                    .into_element()
            }))
            .into_element()
    };
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(8.)
        .padding(Gaps::new_symmetric(12., 22.))
        .background(Color::from_argb(96, 8, 13, 20))
        .backdrop_blur(18.)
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
