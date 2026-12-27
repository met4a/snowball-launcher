use freya::prelude::*;
use freya::router::RouterContext;
use oneclient_common::parse_mc_version;
use oneclient_core::ExternalLauncher;
use oneclient_core::clusters::Cluster;
use oneclient_core::settings::ViewLayout;

use super::dock::InstanceDock;
use crate::components::{
    Button, ClusterMenuTarget, FilterMenu, FilterOption, Icon, IconType, InstanceRow, ScrollArea,
    Segment, SegmentedControl, TextInput, VersionCard, behind_dock, dock_place, dock_room,
    sidebar_width,
};
use crate::hooks::{
    external_launchers, settled_or_loading, use_active_cluster_id, use_clusters, use_dispatch,
    use_external_launchers, use_settings_snapshot, use_view_state,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{PAGE_PADDING_PX, colors, rounded, text_size};
use crate::ui::{border_all_color, columns_for, fixed_grid, window_logical_size};
use crate::utils::{
    ClusterGroups, GridSelection, ReleaseLine, default_line, default_loader, default_version_key,
    resolve_cluster, sort_clusters_for_home, split_clusters, version_sort_key,
};
use crate::view::app::clusters::CreateInstanceModal;

const CARD_GAP_PX: f32 = 14.;
const CARD_MIN_WIDTH_PX: f32 = 210.;
const MAX_COLUMNS: usize = 6;
const ROW_GAP_PX: f32 = 2.;
const INLINE_SEARCH_MIN_PX: f32 = 760.;
const SEARCH_WIDTH_PX: f32 = 220.;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Filter {
    All,
    OneClient,
    Custom,
    Modpacks,
}

impl Filter {
    pub(crate) const ALL: [Filter; 4] = [
        Filter::All,
        Filter::OneClient,
        Filter::Custom,
        Filter::Modpacks,
    ];

    pub(crate) fn shows(self, section: Filter) -> bool {
        self == Filter::All || self == section
    }

    pub(crate) fn of(cluster: &Cluster) -> Self {
        if !cluster.is_isolated() {
            Filter::OneClient
        } else if cluster.linked_modpack_hash.is_some() {
            Filter::Modpacks
        } else {
            Filter::Custom
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Filter::All => t("oneclient.clusters.page.filter.all"),
            Filter::OneClient => "Snowball Client",
            Filter::Custom => t("oneclient.clusters.page.filter.custom"),
            Filter::Modpacks => t("oneclient.clusters.page.filter.modpacks"),
        }
    }
}

pub(crate) fn cluster_matches(cluster: &Cluster, loaders: &[String], needle: &str) -> bool {
    (loaders.is_empty() || loaders.contains(&cluster.mc_loader.to_string()))
        && (needle.is_empty()
            || format!(
                "{} {} {}",
                cluster.name, cluster.mc_version, cluster.mc_loader
            )
            .to_lowercase()
            .contains(needle))
}

pub(crate) fn loader_options(clusters: &[Cluster]) -> Vec<String> {
    let mut loaders: Vec<String> = clusters.iter().map(|c| c.mc_loader.to_string()).collect();
    loaders.sort();
    loaders.dedup();
    loaders
}

pub(crate) fn recent_line_heads(groups: &ClusterGroups) -> Vec<Cluster> {
    sort_clusters_for_home(
        groups
            .values()
            .rev()
            .filter_map(|g| sort_clusters_for_home(g.clone()).into_iter().next())
            .collect(),
    )
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sort {
    RecentFirst,
    OldestFirst,
    NameAsc,
    NameDesc,
    VersionNewest,
    VersionOldest,
}

impl Sort {
    const ALL: [Sort; 6] = [
        Sort::RecentFirst,
        Sort::OldestFirst,
        Sort::NameAsc,
        Sort::NameDesc,
        Sort::VersionNewest,
        Sort::VersionOldest,
    ];

    fn label(self) -> &'static str {
        match self {
            Sort::RecentFirst => t("oneclient.clusters.page.sort.recent"),
            Sort::OldestFirst => t("oneclient.clusters.page.sort.oldest"),
            Sort::NameAsc => t("oneclient.clusters.page.sort.name_asc"),
            Sort::NameDesc => t("oneclient.clusters.page.sort.name_desc"),
            Sort::VersionNewest => t("oneclient.clusters.page.sort.version_newest"),
            Sort::VersionOldest => t("oneclient.clusters.page.sort.version_oldest"),
        }
    }
}

#[derive(PartialEq)]
pub struct Clusters;

impl Component for Clusters {
    fn render(&self) -> impl IntoElement {
        let clusters_query = use_clusters();
        let mut active_id = use_active_cluster_id();
        let show_create = use_state(|| false);
        let show_import = use_state(|| false);
        let mut selected = use_state(|| None::<GridSelection>);
        let mut selected_cluster = use_state(|| None::<i64>);
        let filter = use_state(|| Filter::All);
        let query = use_state(String::new);
        let loaders = use_state(Vec::<String>::new);
        let sort = use_state(|| Sort::RecentFirst);
        let layout = use_view_state("clusters").layout;
        let show_old_instances = !use_settings_snapshot().settings.old_instances_hidden;
        let mut width = use_state(|| {
            let window = window_logical_size().width;
            window - sidebar_width(window)
        });

        let clusters = settled_or_loading(&clusters_query).unwrap_or_default();

        let (groups, instances) = split_clusters(&clusters);
        // Newest version first
        let lines: Vec<ReleaseLine> = groups.keys().rev().copied().collect();

        if lines.is_empty() && instances.is_empty() {
            return rect()
                .vertical()
                .width(Size::fill())
                .height(Size::fill())
                .padding(Gaps::new(12., PAGE_PADDING_PX, 28., PAGE_PADDING_PX))
                .spacing(24.)
                .child(page_header(show_create))
                .maybe_child(show_old_instances.then_some(OldInstances { show_import }))
                .child(
                    rect()
                        .vertical()
                        .width(Size::fill())
                        .main_align(Alignment::Center)
                        .child(
                            label()
                                .text(t("oneclient.clusters.page.syncing"))
                                .font_size(text_size(16.))
                                .color(colors::fg_secondary()),
                        ),
                )
                .maybe_child(create_modal(show_create, show_import));
        }

        let active_cluster = active_id
            .read()
            .and_then(|id| clusters.iter().find(|c| c.id == id).cloned());

        let fallback = || {
            lines
                .first()
                .copied()
                .map(GridSelection::Line)
                .or_else(|| instances.first().map(|c| GridSelection::Instance(c.id)))
        };

        if selected.read().is_none() {
            *selected.write() = match active_cluster.as_ref() {
                Some(cluster) if cluster.is_isolated() => Some(GridSelection::Instance(cluster.id)),
                other => default_line(&groups, other.cloned())
                    .map(GridSelection::Line)
                    .or_else(fallback),
            };
        }

        let current = (*selected.read())
            .filter(|sel| match sel {
                GridSelection::Line(line) => groups.contains_key(line),
                GridSelection::Instance(id) => instances.iter().any(|c| c.id == *id),
            })
            .or_else(fallback);

        if *selected.read() != current {
            *selected.write() = current;
        }

        let line = match current {
            Some(GridSelection::Line(line)) => Some(line),
            _ => None,
        };

        let clusters_for_line = line
            .and_then(|line| groups.get(&line).cloned())
            .unwrap_or_default();

        if line.is_some() && selected_cluster.read().is_none() {
            *selected_cluster.write() =
                default_line_cluster(&clusters_for_line, active_cluster.as_ref());
        }

        let cluster = selected_cluster
            .read()
            .and_then(|id| clusters_for_line.iter().find(|c| c.id == id).cloned())
            .or_else(|| clusters_for_line.first().cloned());

        let instance = match current {
            Some(GridSelection::Instance(id)) => instances.iter().find(|c| c.id == id).cloned(),
            _ => None,
        };

        let content_width = width() - 2. * PAGE_PADDING_PX;
        let grid = *layout.read() == ViewLayout::Grid;
        let (columns, item_height, gap) = if grid {
            (
                columns_for(content_width, CARD_MIN_WIDTH_PX, MAX_COLUMNS, CARD_GAP_PX),
                VersionCard::HEIGHT_PX,
                CARD_GAP_PX,
            )
        } else {
            (1, InstanceRow::HEIGHT_PX, ROW_GAP_PX)
        };
        let inline_search = content_width >= INLINE_SEARCH_MIN_PX;

        let active_filter = *filter.read();
        let needle = query.read().trim().to_lowercase();
        let picked_loaders = loaders.read().clone();
        let matches = |c: &Cluster| cluster_matches(c, &picked_loaders, &needle);

        // One card for each release and one for each instance of your own, the last played first
        let heads = sort_clusters_for_home(
            recent_line_heads(&groups)
                .into_iter()
                .chain(instances.iter().cloned())
                .collect(),
        );
        let cards = shown(&heads.iter().collect::<Vec<_>>(), *sort.read(), |c| {
            active_filter.shows(Filter::of(c))
                && if c.is_isolated() {
                    matches(c)
                } else {
                    ReleaseLine::for_cluster(c).is_some_and(|l| groups[&l].iter().any(matches))
                }
        });

        let available_loaders = loader_options(&clusters);
        let filters = rect()
            .horizontal()
            .spacing(8.)
            .child(filter_menu(&available_loaders, loaders, sort))
            .child(layout_toggle(layout))
            .into_element();

        let line_card = |line: ReleaseLine| {
            let list = &groups[&line];
            let item = GridSelection::Line(line);
            let is_selected = current == Some(item);
            let picked = cluster
                .as_ref()
                .filter(|c| is_selected && list.iter().any(|listed| listed.id == c.id));
            let opens = picked
                .map(|c| c.id)
                .or_else(|| default_line_cluster(list, active_cluster.as_ref()));
            let menu = match list.as_slice() {
                [only] => Some(ClusterMenuTarget::for_cluster(only, true)),
                _ => opens
                    .and_then(|id| list.iter().find(|c| c.id == id))
                    .map(|c| ClusterMenuTarget::for_cluster(c, false)),
            };
            let caption = match (picked, list.as_slice()) {
                (Some(c), _) | (_, [c]) => cluster_caption(c),
                _ => tf("oneclient.clusters.page.instance_count", &[&list.len()]),
            };
            let on_press = move |_| {
                if is_selected {
                    open_instance(opens);
                    return;
                }
                selected.set(Some(item));
                selected_cluster.set(None);
                active_id.set_if_modified(opens);
            };
            if grid {
                VersionCard::new(line, list, caption, is_selected, on_press)
                    .menu(menu)
                    .into_element()
            } else {
                InstanceRow::for_line(line, list, caption, is_selected, on_press)
                    .menu(menu)
                    .into_element()
            }
        };

        let own_card = |c: &Cluster| {
            let item = GridSelection::Instance(c.id);
            let is_selected = current == Some(item);
            let id = c.id;
            let on_press = move |_| {
                if is_selected {
                    open_instance(Some(id));
                    return;
                }
                selected.set(Some(item));
                active_id.set_if_modified(Some(id));
            };
            let menu = Some(ClusterMenuTarget::for_cluster(c, true));
            if grid {
                VersionCard::for_instance(c, is_selected, on_press)
                    .menu(menu)
                    .into_element()
            } else {
                InstanceRow::new(c, is_selected, on_press)
                    .menu(menu)
                    .into_element()
            }
        };

        let cards: Vec<Element> = cards
            .into_iter()
            .filter_map(|c| {
                if c.is_isolated() {
                    Some(own_card(c))
                } else {
                    ReleaseLine::for_cluster(c).map(line_card)
                }
            })
            .collect();

        let dock = instance
            .map(|instance| (instance, Vec::new()))
            .or_else(|| cluster.map(|cluster| (cluster, clusters_for_line)))
            .map(|(cluster, siblings)| {
                dock_place(content_width).child(InstanceDock {
                    cluster,
                    siblings,
                    selected: selected_cluster,
                    width: content_width,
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
                    .child(page_header(show_create))
                    .maybe_child(show_old_instances.then_some(OldInstances { show_import }))
                    .child(toolbar(
                        filter,
                        Filter::ALL,
                        query,
                        inline_search.then(|| filters.clone()),
                    ))
                    .maybe_child((!inline_search).then(|| second_toolbar(query, filters))),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    // Before the cards, so the keyboard gets to the play button without passing
                    // through all of them
                    .maybe_child(dock)
                    .child(if cards.is_empty() {
                        rect()
                            .width(Size::fill())
                            .padding(Gaps::new_symmetric(24., PAGE_PADDING_PX))
                            .child(
                                label()
                                    .text(t("oneclient.clusters.page.no_matches"))
                                    .font_size(text_size(14.))
                                    .color(colors::fg_secondary()),
                            )
                            .into_element()
                    } else {
                        rect()
                            .width(Size::fill())
                            .height(Size::fill())
                            .padding(behind_dock())
                            .child(
                                ScrollArea::new()
                                    .width(Size::fill())
                                    .height(Size::fill())
                                    .padding(dock_room())
                                    .child(fixed_grid(cards, columns, item_height, gap)),
                            )
                            .into_element()
                    }),
            )
            .maybe_child(create_modal(show_create, show_import))
    }
}

fn open_instance(id: Option<i64>) {
    if let Some(cluster_id) = id {
        let _ = RouterContext::get().push(Route::ClusterOverview { cluster_id });
    }
}

fn create_modal(mut show_create: State<bool>, mut show_import: State<bool>) -> Option<Element> {
    if *show_import.read() {
        return Some(
            CreateInstanceModal::new(move |()| show_import.set(false))
                .for_import()
                .into_element(),
        );
    }
    show_create
        .read()
        .then(|| CreateInstanceModal::new(move |()| show_create.set(false)).into_element())
}

/// Offers what is still in the previous Snowball launcher. Its own component, so the folders are
/// only looked through while the note is wanted
#[derive(PartialEq)]
struct OldInstances {
    show_import: State<bool>,
}

impl Component for OldInstances {
    fn render(&self) -> impl IntoElement {
        let dispatch = use_dispatch();
        let mut show_import = self.show_import;
        let count = external_launchers(&use_external_launchers())
            .unwrap_or_default()
            .iter()
            .filter(|found| found.launcher == ExternalLauncher::Snowball)
            .map(|found| found.instances.len())
            .sum::<usize>();
        if count == 0 {
            return rect().into_element();
        }

        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(12.)
            .padding(Gaps::new_symmetric(12., 14.))
            .corner_radius(rounded(12.))
            .background(colors::page_elevated())
            .border(border_all_color(1., colors::component_border()))
            .child(Icon::new(IconType::FolderDownload).size(20.))
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.))
                    .spacing(2.)
                    .child(
                        label()
                            .text(if count == 1 {
                                t("oneclient.clusters.page.old_instances.title.one").to_string()
                            } else {
                                tf(
                                    "oneclient.clusters.page.old_instances.title.other",
                                    &[&count],
                                )
                            })
                            .font_size(text_size(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .color(colors::fg_primary()),
                    )
                    .child(
                        label()
                            .text(t("oneclient.clusters.page.old_instances.body"))
                            .font_size(text_size(12.))
                            .color(colors::fg_secondary()),
                    ),
            )
            .child(
                Button::new()
                    .ghost()
                    .small()
                    .on_press(move |_| dispatch.hide_old_instances())
                    .text(t("oneclient.clusters.page.old_instances.hide")),
            )
            .child(
                Button::new()
                    .primary()
                    .small()
                    .on_press(move |_| show_import.set(true))
                    .text(t("oneclient.clusters.page.old_instances.import")),
            )
            .into_element()
    }
}

pub(crate) fn shown<'a>(
    list: &[&'a Cluster],
    sort: Sort,
    keep: impl Fn(&Cluster) -> bool,
) -> Vec<&'a Cluster> {
    let mut list: Vec<&Cluster> = list.iter().copied().filter(|c| keep(c)).collect();
    match sort {
        Sort::RecentFirst => {}
        Sort::OldestFirst => list.reverse(),
        Sort::NameAsc => list.sort_by_key(|c| c.name.to_lowercase()),
        Sort::NameDesc => list.sort_by_key(|c| std::cmp::Reverse(c.name.to_lowercase())),
        Sort::VersionNewest => {
            list.sort_by(|a, b| compare_versions(&a.mc_version, &b.mc_version, true))
        }
        Sort::VersionOldest => {
            list.sort_by(|a, b| compare_versions(&a.mc_version, &b.mc_version, false))
        }
    }
    list
}

/// Orders Minecraft versions numerically, so `1.21.10` comes after `1.21.2`, and versions that
/// don't parse, like snapshots, go last either way
fn compare_versions(a: &str, b: &str, newest_first: bool) -> std::cmp::Ordering {
    let key = |version: &str| Some(version_sort_key(version)).filter(|key| *key != (0, 0, 0));
    match (key(a), key(b)) {
        (Some(a), Some(b)) if newest_first => b.cmp(&a),
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

pub(super) fn cluster_caption(cluster: &Cluster) -> String {
    format!("{} {}", cluster.mc_version, cluster.mc_loader)
}

pub(super) fn picker_caption(cluster: &Cluster) -> String {
    if cluster.has_own_name() {
        format!("{}, {}", cluster.name, cluster_caption(cluster))
    } else {
        cluster_caption(cluster)
    }
}

fn default_line_cluster(clusters: &[Cluster], active: Option<&Cluster>) -> Option<i64> {
    if let Some(active) = active.filter(|a| clusters.iter().any(|c| c.id == a.id)) {
        return Some(active.id);
    }
    let preferred_key = active
        .and_then(|c| parse_mc_version(&c.mc_version))
        .and_then(|p| p.key());
    resolve_cluster(
        clusters,
        default_version_key(clusters, preferred_key),
        default_loader(clusters, active.map(|c| c.mc_loader)),
    )
    .map(|c| c.id)
}

pub(crate) fn section_header(title: &str, caption: &str) -> Element {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(10.)
        .child(
            label()
                .text(title.to_string())
                .font_size(text_size(14.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(caption.to_string())
                .font_size(text_size(12.))
                .color(colors::fg_secondary()),
        )
        .into_element()
}

/// Which instances to show on the left, looking for one on the right
pub(crate) fn toolbar(
    filter: State<Filter>,
    options: impl IntoIterator<Item = Filter>,
    query: State<String>,
    inline_filters: Option<Element>,
) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .content(Content::Flex)
        .child(
            SegmentedControl::new(filter).height(36.).segments(
                options
                    .into_iter()
                    .map(|option| Segment::new(option).label(option.label())),
            ),
        )
        .child(rect().width(Size::flex(1.0)))
        .maybe_child(inline_filters.map(|filters| {
            rect()
                .horizontal()
                .spacing(8.)
                .child(search_input(query, Size::px(SEARCH_WIDTH_PX)))
                .child(filters)
                .into_element()
        }))
}

/// The search on a line of its own, where the window is too narrow for one
pub(crate) fn second_toolbar(query: State<String>, filters: Element) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(8.)
        .child(search_input(query, Size::flex(1.)))
        .child(filters)
        .into_element()
}

pub(crate) fn filter_menu(
    available: &[String],
    mut loaders: State<Vec<String>>,
    mut sort: State<Sort>,
) -> Element {
    let picked = loaders.read().clone();
    let sort_by = *sort.read();

    FilterMenu::new(!picked.is_empty() || sort_by != Sort::RecentFirst)
        .section(
            t("oneclient.clusters.page.sort_by"),
            Sort::ALL.map(|option| {
                FilterOption::new(option.label(), sort_by == option, move |()| {
                    sort.set(option)
                })
            }),
        )
        .section(
            t("oneclient.clusters.page.loader"),
            available.iter().map(|loader| {
                let name = loader.clone();
                FilterOption::new(loader.clone(), picked.contains(loader), move |()| {
                    let mut next = loaders.peek().clone();
                    if next.contains(&name) {
                        next.retain(|l| *l != name);
                    } else {
                        next.push(name.clone());
                    }
                    loaders.set(next);
                })
            }),
        )
        .into_element()
}

fn layout_toggle(layout: State<ViewLayout>) -> Element {
    SegmentedControl::new(layout)
        .height(34.)
        .icon_size(15.)
        .equal_width(34.)
        .segment(Segment::new(ViewLayout::List).icon(IconType::ParagraphWrap))
        .segment(Segment::new(ViewLayout::Grid).icon(IconType::DotsGrid))
        .into_element()
}

pub(crate) fn search_input(query: State<String>, width: Size) -> Element {
    TextInput::new(query)
        .search()
        .clearable()
        .width(width)
        .height(Size::px(34.))
        .placeholder(t("oneclient.clusters.page.search"))
        .leading(
            Icon::new(IconType::SearchMd)
                .size(14.)
                .color(colors::fg_secondary())
                .into_element(),
        )
        .into_element()
}

fn page_header(mut show_create: State<bool>) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .cross_align(Alignment::End)
        .content(Content::Flex)
        .spacing(16.)
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.))
                .spacing(6.)
                .child(
                    label()
                        .text(t("oneclient.clusters.page.title"))
                        .font_size(text_size(32.))
                        .font_weight(FontWeight::SEMI_BOLD)
                        .color(colors::fg_strong()),
                )
                .child(
                    label()
                        .text(t("oneclient.clusters.page.description"))
                        .font_size(text_size(13.))
                        .color(colors::fg_secondary()),
                ),
        )
        .child(
            Button::new()
                .primary()
                .on_press(move |_| show_create.set(true))
                .child(Icon::new(IconType::Plus).size(16.))
                .text(t("oneclient.clusters.page.new_instance")),
        )
}

#[cfg(test)]
mod version_sort_tests {
    use super::compare_versions;

    fn sorted(newest_first: bool) -> Vec<&'static str> {
        let mut list = vec![
            "1.21.10", "26.1.2", "1.8.9", "25w14a", "1.21.2", "26.3", "1.21",
        ];
        list.sort_by(|a, b| compare_versions(a, b, newest_first));
        list
    }

    #[test]
    fn versions_sort_by_number_not_by_text() {
        assert_eq!(
            sorted(true),
            [
                "26.3", "26.1.2", "1.21.10", "1.21.2", "1.21", "1.8.9", "25w14a"
            ]
        );
        assert_eq!(
            sorted(false),
            [
                "1.8.9", "1.21", "1.21.2", "1.21.10", "26.1.2", "26.3", "25w14a"
            ]
        );
    }
}
