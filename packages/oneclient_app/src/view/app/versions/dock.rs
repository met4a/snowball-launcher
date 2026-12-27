use freya::prelude::*;
use freya::router::RouterContext;
use oneclient_core::clusters::Cluster;

use crate::components::{Button, Dropdown, Icon, IconType, LaunchButton, VersionPicture};
use crate::i18n::{t, tf};
use crate::motion::use_arrival;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

pub(super) const HEIGHT_PX: f32 = 80.;
const PICTURE_WIDTH_PX: f32 = 45.;
const PLAY_WIDTH_PX: f32 = 164.;

/// The picked version, and everything needed to play it
#[derive(PartialEq)]
pub(super) struct Dock {
    pub version: String,
    pub name: Option<&'static str>,
    pub released: Option<String>,
    pub art: String,
    /// The instances on this version, the last played first
    pub instances: Vec<Cluster>,
    pub creating: State<Option<String>>,
}

impl Component for Dock {
    fn render(&self) -> impl IntoElement {
        let chosen = use_state(|| None::<i64>);
        let instance = (*chosen.read())
            .and_then(|id| self.instances.iter().find(|instance| instance.id == id))
            .or_else(|| self.instances.first());

        // What it says arrives a moment after the version is picked, so the change is noticed
        let here = use_arrival(&self.version);

        let about = match (self.name, &self.released) {
            (Some(name), Some(released)) => tf("oneclient.app.versions.about", &[&name, released]),
            (Some(name), None) => name.to_string(),
            (None, Some(released)) => tf("oneclient.app.versions.released", &[released]),
            (None, None) => String::new(),
        };

        let version = self.version.clone();
        let mut creating = self.creating;
        let others = self.instances.len() > 1;

        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::px(HEIGHT_PX))
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(14.)
            .padding(Gaps::new(10., 16., 10., 10.))
            .corner_radius(rounded(20.))
            // Solid, since cards slide under it
            .background(colors::page_elevated())
            .border(border_all_color(1., colors::glass_rim()))
            .shadow(Shadow::from((
                0.,
                10.,
                34.,
                0.,
                Color::from_argb(90, 0, 0, 0),
            )))
            .child(
                rect()
                    .width(Size::px(PICTURE_WIDTH_PX))
                    .height(Size::fill())
                    .corner_radius(rounded(11.))
                    .overflow(Overflow::Clip)
                    .opacity(here)
                    .scale(0.86 + 0.14 * here)
                    .child(VersionPicture {
                        path: self.art.clone(),
                        width: PICTURE_WIDTH_PX,
                    }),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .opacity(here)
                    .child(
                        label()
                            .text(tf("oneclient.app.versions.minecraft", &[&self.version]))
                            .font_size(text_size(19.))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .color(colors::fg_strong()),
                    )
                    .child(
                        label()
                            .text(about)
                            .font_size(text_size(13.))
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .color(colors::fg_secondary()),
                    ),
            )
            .maybe_child(
                instance
                    .filter(|_| others)
                    .map(|instance| instance_menu(instance, &self.instances, chosen)),
            )
            .maybe_child(instance.map(|instance| {
                let cluster_id = instance.id;
                Button::new()
                    .secondary()
                    .large()
                    .height(Size::px(44.))
                    .padding(Gaps::new_symmetric(0., 16.))
                    .font_size(text_size(14.))
                    .tooltip(instance.name.clone())
                    .on_press(move |_| {
                        let _ = RouterContext::get().push(Route::ClusterOverview { cluster_id });
                    })
                    .text(t("oneclient.app.versions.open_instance"))
            }))
            .child(match instance {
                Some(instance) => LaunchButton::new(instance)
                    .large()
                    .width(Size::px(PLAY_WIDTH_PX))
                    .into_element(),
                None => Button::new()
                    .primary()
                    .large()
                    .width(Size::px(PLAY_WIDTH_PX))
                    .height(Size::px(44.))
                    .padding(Gaps::new_symmetric(0., 14.))
                    .font_size(text_size(14.))
                    .font_weight(FontWeight::SEMI_BOLD)
                    .on_press(move |_| creating.set(Some(version.clone())))
                    .child(Icon::new(IconType::Plus).size(16.))
                    .text(t("oneclient.app.versions.create_instance"))
                    .into_element(),
            })
    }
}

fn instance_menu(
    current: &Cluster,
    instances: &[Cluster],
    mut chosen: State<Option<i64>>,
) -> impl IntoElement {
    let others: Vec<&Cluster> = instances
        .iter()
        .filter(|other| other.id != current.id)
        .collect();
    let ids: Vec<i64> = others.iter().map(|other| other.id).collect();
    let label = |instance: &Cluster| {
        if instance.has_own_name() {
            instance.name.clone()
        } else {
            instance.mc_loader.to_string()
        }
    };
    Dropdown::new(label(current), others.into_iter().map(label).collect())
        .outlined()
        .width(Size::px(150.))
        .height(Size::px(44.))
        .on_select(move |index: usize| {
            if let Some(id) = ids.get(index) {
                chosen.set(Some(*id));
            }
        })
}
