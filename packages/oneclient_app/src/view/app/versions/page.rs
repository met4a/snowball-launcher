use std::sync::Arc;

use freya::prelude::*;
use oneclient_core::GameVersionKind;
use oneclient_core::clusters::Cluster;

use super::card::Card;
use super::dock::{self, Dock};
use crate::components::{
    Button, Icon, IconType, ScrollArea, TabBar, TabItem, TextInput, sidebar_width,
};
use crate::hooks::{
    game_versions, query_error, settled_or_loading, use_active_cluster_id, use_clusters,
    use_game_versions,
};
use crate::i18n::{t, tf};
use crate::motion::use_tab_slide;
use crate::theme::{PAGE_PADDING_PX, colors, text_size};
use crate::ui::window_logical_size;
use crate::utils::{default_cluster, sort_clusters_for_home, version_sort_key};
use crate::version_library::{art_of, has_card, update_of};
use crate::view::app::clusters::CreateInstanceModal;

const GAP_PX: f32 = 16.;
const DOCK_INSET_PX: f32 = 20.;
/// Every nested element is drawn a level above the one it is in, so this has to clear the words
/// deep inside a card
const DOCK_LAYER: i16 = 64;
const SEARCH_WIDTH_PX: f32 = 230.;
/// How tall a picture is for its width
const SHAPE: f32 = 4. / 3.;
/// Blank cards shown while the list of versions loads
const LOADING_CARDS: usize = 12;

/// A version with a card, and what is known about it
#[derive(Clone, PartialEq, Debug)]
struct Entry {
    version: String,
    name: Option<&'static str>,
    released: Option<String>,
    ready: bool,
}

impl Entry {
    fn new(version: &str, released: Option<String>, clusters: &[Cluster]) -> Self {
        Self {
            version: version.to_string(),
            name: update_of(version).map(|update| update.name),
            released,
            ready: clusters.iter().any(|cluster| cluster.mc_version == version),
        }
    }

    fn matches(&self, needle: &str) -> bool {
        self.version.starts_with(needle)
            || self
                .name
                .is_some_and(|name| name.to_lowercase().contains(needle))
    }
}

/// Every Minecraft version as a library of cards, with a bar below to play the picked one
#[derive(PartialEq)]
pub struct Versions;

impl Component for Versions {
    fn render(&self) -> impl IntoElement {
        let versions_query = use_game_versions();
        let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
        let mut active_id = use_active_cluster_id();
        let active = *active_id.read();
        let picked = use_state(|| None::<String>);
        let mut creating = use_state(|| None::<String>);
        let mut only_ready = use_state(|| false);
        let query = use_state(String::new);
        let mut width = use_state(|| {
            let window = window_logical_size().width;
            window - sidebar_width(window)
        });

        let failed = query_error(&versions_query).is_some();
        let released = game_versions(&versions_query);
        let loading = released.is_none() && !failed;
        let entries = entries(
            released
                .iter()
                .flat_map(|versions| versions.iter())
                .filter(|version| version.kind == GameVersionKind::Release)
                .map(|version| (version.id.as_str(), version.released.as_str())),
            &clusters,
        );

        let needle = query.read().trim().to_lowercase();
        let shown: Arc<[Entry]> = entries
            .iter()
            .filter(|entry| entry.ready || !only_ready())
            .filter(|entry| entry.matches(&needle))
            .cloned()
            .collect();

        let current = picked
            .read()
            .clone()
            .or_else(|| default_cluster(clusters.clone(), active).map(|c| c.mc_version))
            .and_then(|version| entries.iter().find(|entry| entry.version == version))
            .or_else(|| entries.first())
            .cloned();

        // The instances on the version in the dock, the last played first
        let instances = sort_clusters_for_home(
            clusters
                .iter()
                .filter(|cluster| {
                    current
                        .as_ref()
                        .is_some_and(|entry| cluster.mc_version == entry.version)
                })
                .cloned()
                .collect(),
        );
        let instance = default_cluster(instances.clone(), active);

        // A version picked here is played on that instance, so Mods and Browse go to it as well
        let picks = instance
            .as_ref()
            .filter(|_| picked.read().is_some())
            .map(|instance| instance.id);
        use_side_effect_with_deps(&picks, move |&picks| {
            if picks.is_some() {
                active_id.set_if_modified(picks);
            }
        });

        let content_width = width() - 2. * PAGE_PADDING_PX;
        let columns = columns_for(content_width);
        let card_width = (content_width - GAP_PX * (columns as f32 - 1.)) / columns as f32;

        let tabs = [
            (t("oneclient.app.versions.tab.all"), false),
            (t("oneclient.app.versions.tab.ready"), true),
        ]
        .map(|(name, ready)| {
            TabItem::new(name, only_ready() == ready).on_press(move |_| only_ready.set(ready))
        });

        let selected = current.as_ref().map(|entry| entry.version.clone());
        let reset = u64::from(only_ready()) << 32 | needle.len() as u64;
        let grid = ScrollArea::new()
            .width(Size::fill())
            .height(Size::fill())
            .reset_key(reset)
            // The room at the sides is inside, so a lifted card's glow isn't cut off
            .padding(Gaps::new(
                18.,
                PAGE_PADDING_PX,
                dock::HEIGHT_PX / 2. + 24.,
                PAGE_PADDING_PX,
            ));
        let grid = if loading {
            grid.lazy_grid(
                LOADING_CARDS,
                card_width * SHAPE,
                GAP_PX,
                1.,
                columns,
                |_| blank_card(),
            )
        } else {
            grid.lazy_grid(shown.len(), card_width * SHAPE, GAP_PX, 1., columns, {
                let shown = shown.clone();
                move |index| {
                    let entry = &shown[index];
                    Card {
                        version: entry.version.clone(),
                        name: entry.name,
                        art: art_of(&entry.version),
                        width: card_width,
                        ready: entry.ready,
                        selected: selected.as_deref() == Some(entry.version.as_str()),
                        picked,
                    }
                    .into_element()
                }
            })
        };

        let slide = use_tab_slide(usize::from(only_ready()));
        let nothing = (!loading && shown.is_empty()).then(|| {
            if needle.is_empty() {
                t("oneclient.app.versions.none_ready").to_string()
            } else {
                tf("oneclient.app.versions.no_matches", &[&query.read().trim()])
            }
        });

        let dock = current.map(|entry| {
            rect()
                .position(
                    Position::new_absolute()
                        .left(PAGE_PADDING_PX)
                        .right(PAGE_PADDING_PX)
                        .bottom(DOCK_INSET_PX),
                )
                .width(Size::px(content_width))
                .layer(Layer::Relative(DOCK_LAYER))
                .child(Dock {
                    art: art_of(&entry.version),
                    version: entry.version,
                    name: entry.name,
                    released: entry.released,
                    instance,
                    instances,
                    creating,
                })
        });

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .on_sized(move |event: Event<SizedEventData>| {
                let next = event.data().area.width();
                if (next - *width.peek()).abs() > 0.5 {
                    width.set(next);
                }
            })
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .padding(Gaps::new(12., PAGE_PADDING_PX, 0., PAGE_PADDING_PX))
                    .spacing(18.)
                    .child(header())
                    .child(toolbar(tabs, query))
                    .maybe_child(failed.then(|| {
                        offline_note(move |_| {
                            versions_query.invalidate();
                        })
                    })),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    // Before the cards, so the keyboard gets to the play button without passing
                    // through all of them
                    .maybe_child(dock)
                    .child(match nothing {
                        Some(text) => rect()
                            .width(Size::fill())
                            .padding(Gaps::new_symmetric(24., PAGE_PADDING_PX))
                            .child(
                                label()
                                    .text(text)
                                    .font_size(text_size(14.))
                                    .color(colors::fg_secondary()),
                            )
                            .into_element(),
                        None => slide(rect())
                            .width(Size::fill())
                            .height(Size::fill())
                            // Ends behind the dock, so cards slide under it and none show below
                            .padding(Gaps::new(0., 0., DOCK_INSET_PX + dock::HEIGHT_PX / 2., 0.))
                            .child(grid)
                            .into_element(),
                    }),
            )
            .maybe_child(creating.read().clone().map(|version| {
                CreateInstanceModal::new(move |()| creating.set(None))
                    .for_version(version)
                    .into_element()
            }))
    }
}

/// Newest first. Versions someone has set up are listed even when the full list can't be loaded
fn entries<'a>(
    released: impl Iterator<Item = (&'a str, &'a str)>,
    clusters: &[Cluster],
) -> Vec<Entry> {
    let mut entries: Vec<Entry> = released
        .filter(|(version, _)| has_card(version))
        .map(|(version, date)| Entry::new(version, Some(date.to_string()), clusters))
        .collect();
    if entries.is_empty() {
        entries = clusters
            .iter()
            .filter(|cluster| has_card(&cluster.mc_version))
            .map(|cluster| Entry::new(&cluster.mc_version, None, clusters))
            .collect();
    }
    entries.sort_by_key(|entry| std::cmp::Reverse(version_sort_key(&entry.version)));
    entries.dedup_by(|a, b| a.version == b.version);
    entries
}

/// Cards stay near the size of a game's box: more of them on a wide window, not bigger ones
fn columns_for(width: f32) -> usize {
    let smallest = if width < 900. { 160. } else { 184. };
    (((width + GAP_PX) / (smallest + GAP_PX)) as usize).max(2)
}

fn header() -> impl IntoElement {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(6.)
        .child(
            label()
                .text(t("oneclient.app.versions.title"))
                .font_size(text_size(32.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_strong()),
        )
        .child(
            label()
                .text(t("oneclient.app.versions.description"))
                .font_size(text_size(13.))
                .color(colors::fg_secondary()),
        )
}

fn toolbar(tabs: [TabItem; 2], query: State<String>) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::px(44.))
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .border(
            Border::new()
                .fill(colors::component_border())
                .width(BorderWidth {
                    top: 0.,
                    right: 0.,
                    bottom: 1.,
                    left: 0.,
                }),
        )
        .child(
            TabBar::new()
                .width(Size::auto())
                .height(Size::fill())
                .spacing(24.)
                .font_size(text_size(14.))
                .tabs(tabs),
        )
        .child(rect().width(Size::flex(1.0)))
        .child(search(query))
}

fn search(query: State<String>) -> Element {
    TextInput::new(query)
        .search()
        .clearable()
        .width(Size::px(SEARCH_WIDTH_PX))
        .height(Size::px(34.))
        .placeholder(t("oneclient.app.versions.search"))
        .leading(
            Icon::new(IconType::SearchMd)
                .size(14.)
                .color(colors::fg_secondary())
                .into_element(),
        )
        .into_element()
}

fn offline_note(on_press: impl Into<EventHandler<Event<PressEventData>>>) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(12.)
        .child(
            label()
                .text(t("oneclient.app.versions.offline"))
                .width(Size::flex(1.0))
                .font_size(text_size(13.))
                .color(colors::fg_secondary()),
        )
        .child(
            Button::new()
                .secondary()
                .on_press(on_press)
                .text(t("oneclient.common.try_again")),
        )
}

fn blank_card() -> Element {
    rect()
        .width(Size::fill())
        .height(Size::fill())
        .corner_radius(crate::theme::rounded(16.))
        .background(colors::component_bg())
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASED: [(&str, &str); 6] = [
        ("1.8.9", "03 Dec 2015"),
        ("26.4.1", "17 Dec 2026"),
        ("1.7.10", "14 May 2014"),
        ("1.21.10", "07 Oct 2025"),
        ("1.21.9", "30 Sep 2025"),
        ("27.1", "01 Apr 2027"),
    ];

    #[test]
    fn versions_are_listed_newest_first_from_1_8_9_on() {
        let entries = entries(RELEASED.into_iter(), &[]);
        let versions: Vec<&str> = entries.iter().map(|entry| entry.version.as_str()).collect();
        assert_eq!(versions, ["27.1", "26.4.1", "1.21.10", "1.21.9", "1.8.9"]);
        assert_eq!(entries[0].name, None);
        assert_eq!(entries[1].name, Some("Deep Freeze"));
    }

    #[test]
    fn search_finds_numbers_from_the_start_and_names_anywhere() {
        let entry = Entry::new("1.21.9", None, &[]);
        assert!(entry.matches("1.21"));
        assert!(entry.matches("copper"));
        assert!(!entry.matches("21.9"));
        assert!(entry.matches(""));
    }

    #[test]
    fn wide_windows_get_more_cards_rather_than_bigger_ones() {
        assert_eq!(columns_for(746.), 4);
        assert_eq!(columns_for(1002.), 5);
        assert_eq!(columns_for(1642.), 8);
        assert_eq!(columns_for(100.), 2);
    }
}
