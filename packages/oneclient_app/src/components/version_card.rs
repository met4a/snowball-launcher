use freya::prelude::*;
use oneclient_core::clusters::Cluster;

use crate::components::cluster_menu::open_menu_at;
use crate::components::{ART_PREVIEW_EDGE, ClusterContextMenu, ClusterMenuTarget, DynamicArt};
use crate::i18n::{t, tf};
use crate::motion::{Spring, use_spring};
use crate::sound::{self, Sound};
use crate::theme::{colors, rounded, text_size};
use crate::ui::{border_all_color, last_played_label};
use crate::utils::{GridSelection, ReleaseLine, line_art_key, line_title};

const RADIUS_PX: f32 = 18.;
/// The frame around the picture
const FRAME_PX: f32 = 7.;
/// How much a card grows as it lifts, and how far its picture leans in
const LIFT: f32 = 0.02;
const LEAN: f32 = 0.05;

/// An instance as a framed picture, with its name below
pub struct VersionCard {
    pub key: GridSelection,
    pub art: DynamicArt,
    pub title: String,
    pub caption: String,
    pub played: String,
    pub badge: Option<String>,
    pub selected: bool,
    pub on_press: EventHandler<Event<PressEventData>>,
    pub menu: Option<ClusterMenuTarget>,
}

impl VersionCard {
    pub const HEIGHT_PX: f32 = 196.;

    pub fn menu(mut self, target: Option<ClusterMenuTarget>) -> Self {
        self.menu = target;
        self
    }

    pub fn new(
        line: ReleaseLine,
        clusters: &[Cluster],
        caption: String,
        selected: bool,
        on_press: impl Into<EventHandler<Event<PressEventData>>>,
    ) -> Self {
        Self {
            key: GridSelection::Line(line),
            art: DynamicArt::for_version(line.major, line_art_key(line, clusters), None)
                .max_edge(ART_PREVIEW_EDGE),
            title: line_title(line, clusters),
            caption,
            played: last_played_label(clusters.iter().filter_map(|c| c.last_played).max()),
            badge: (clusters.len() > 1).then(|| {
                tf(
                    "oneclient.components.version_card.instances",
                    &[&clusters.len()],
                )
            }),
            selected,
            on_press: on_press.into(),
            menu: None,
        }
    }

    pub fn for_instance(
        cluster: &Cluster,
        selected: bool,
        on_press: impl Into<EventHandler<Event<PressEventData>>>,
    ) -> Self {
        Self {
            key: GridSelection::Instance(cluster.id),
            art: DynamicArt::for_cluster(cluster).max_edge(ART_PREVIEW_EDGE),
            title: cluster.name.clone(),
            caption: format!("{} {}", cluster.mc_version, cluster.mc_loader),
            played: last_played_label(cluster.last_played),
            badge: cluster
                .linked_modpack_hash
                .is_some()
                .then(|| t("oneclient.clusters.page.type.modpack").to_string()),
            selected,
            on_press: on_press.into(),
            menu: None,
        }
    }
}

impl PartialEq for VersionCard {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
            && self.art == other.art
            && self.title == other.title
            && self.caption == other.caption
            && self.played == other.played
            && self.badge == other.badge
            && self.selected == other.selected
            && self.menu == other.menu
    }
}

impl Component for VersionCard {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let menu_at = use_state(|| None::<(f32, f32)>);

        let a11y_id = use_a11y();
        let focused = use_focus(a11y_id)().is_focused();
        let raised = hovering() || focused;
        let lift = use_spring(if raised { 1. } else { 0. }, Spring::LIFT);
        let on_press = self.on_press.clone();

        let border = if self.selected || focused {
            border_all_color(2., colors::brand())
        } else if raised {
            border_all_color(1., colors::component_border_hover())
        } else {
            border_all_color(1., colors::component_border())
        };

        rect()
            .key(self.key)
            .vertical()
            .width(Size::fill())
            .height(Size::px(Self::HEIGHT_PX))
            .content(Content::Flex)
            .padding(FRAME_PX)
            .corner_radius(rounded(RADIUS_PX))
            .background(if self.selected {
                colors::component_bg_hover()
            } else {
                colors::glass()
            })
            .border(border.alignment(BorderAlignment::Inner))
            .scale(1. + LIFT * lift)
            .cursor(CursorIcon::Pointer)
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(format!("{}, {}", self.title, self.caption))
            .on_press(move |e| {
                sound::play(Sound::Switch);
                on_press.call(e);
            })
            .maybe(self.menu.is_some(), |el| {
                el.on_secondary_down(open_menu_at(menu_at))
            })
            .on_pointer_enter(move |_| hovering.set(true))
            .on_pointer_leave(move |_| hovering.set(false))
            .maybe_child(self.menu.clone().map(|target| {
                ClusterContextMenu {
                    target,
                    position: menu_at,
                }
                .into_element()
            }))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .corner_radius(rounded(RADIUS_PX - FRAME_PX))
                    .overflow(Overflow::Clip)
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::fill())
                            .scale(1. + LEAN * lift)
                            .child(self.art.clone()),
                    )
                    .maybe_child(self.badge.clone().map(badge)),
            )
            .child(self.words())
    }
}

impl VersionCard {
    fn words(&self) -> impl IntoElement {
        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::End)
            .spacing(8.)
            .padding(Gaps::new(9., 6., 4., 6.))
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .spacing(1.)
                    .child(
                        label()
                            .text(self.title.clone())
                            .font_size(text_size(15.))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .color(colors::fg_strong()),
                    )
                    .child(quiet(self.caption.clone())),
            )
            .child(quiet(self.played.clone()))
    }
}

fn quiet(text: String) -> impl IntoElement {
    label()
        .text(text)
        .font_size(text_size(12.))
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
        .color(colors::fg_secondary())
}

fn badge(text: String) -> impl IntoElement {
    rect()
        .position(Position::new_absolute().top(8.).right(8.))
        .layer(Layer::Relative(4))
        .padding(Gaps::new_symmetric(4., 9.))
        .corner_radius(rounded(10.))
        .background(Color::from_argb(170, 8, 13, 20))
        .child(
            label()
                .text(text)
                .font_size(text_size(11.5))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::on_media()),
        )
}
