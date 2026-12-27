use std::sync::Arc;

use freya::prelude::*;
use oneclient_events::Level;

use super::index::{go, pane};
use crate::components::{Button, Icon, IconType, ScrollArea, Segment, SegmentedControl};
use crate::hooks::{use_game_snapshot, use_notifications_snapshot};
use crate::i18n::t;
use crate::motion::use_tab_slide;
use crate::notifications::InboxEntry;
use crate::routes::Route;
use crate::theme::{self, colors, text_size};
use crate::ui::relative_time;

const BODY_HEIGHT_PX: f32 = 190.;
const SHOWN_LINES: usize = 300;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Activity,
    Technical,
}

/// What the launcher and the game are doing
#[derive(PartialEq)]
pub(super) struct ActivityCard {
    pub cluster_id: i64,
}

impl Component for ActivityCard {
    fn render(&self) -> impl IntoElement {
        let tab = use_state(|| Tab::Activity);
        let game = use_game_snapshot();
        let inbox = use_notifications_snapshot().inbox;
        let cluster_id = self.cluster_id;

        let slide = use_tab_slide(usize::from(tab() == Tab::Technical));
        let body = match tab() {
            Tab::Activity if inbox.is_empty() => {
                hint(t("oneclient.app.home.activity.empty")).into_element()
            }
            Tab::Activity => ScrollArea::new()
                .height(Size::px(BODY_HEIGHT_PX))
                .spacing(12.)
                .children(inbox.iter().rev().map(|entry| line(entry).into_element()))
                .into_element(),
            Tab::Technical => technical(&game.logs_for(cluster_id)).into_element(),
        };

        pane()
            .vertical()
            .width(Size::fill())
            .padding(Gaps::new_all(14.))
            .spacing(12.)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .child(
                        SegmentedControl::new(tab)
                            .height(30.)
                            .segment(
                                Segment::new(Tab::Activity)
                                    .label(t("oneclient.app.home.activity.activity")),
                            )
                            .segment(
                                Segment::new(Tab::Technical)
                                    .label(t("oneclient.app.home.activity.technical")),
                            ),
                    )
                    .child(rect().width(Size::flex(1.0)))
                    .child(
                        Button::new()
                            .ghost()
                            .small()
                            .on_press(move |_| go(Route::ClusterLogs { cluster_id }))
                            .text(t("oneclient.app.home.activity.all_logs")),
                    ),
            )
            .child(
                slide(rect())
                    .width(Size::fill())
                    .height(Size::px(BODY_HEIGHT_PX))
                    .child(body),
            )
    }
}

fn hint(text: &'static str) -> impl IntoElement {
    rect()
        .width(Size::fill())
        .height(Size::fill())
        .padding(Gaps::new_symmetric(6., 4.))
        .child(
            label()
                .text(text)
                .font_size(text_size(13.5))
                .color(colors::fg_secondary()),
        )
}

fn line(entry: &InboxEntry) -> impl IntoElement {
    let color = match entry.level {
        Level::Error => colors::danger(),
        _ if entry.is_loading => colors::brand(),
        _ => colors::fg_secondary(),
    };
    let icon = match entry.level {
        Level::Error => IconType::AlertTriangle,
        _ => entry.icon.unwrap_or(IconType::CheckCircle),
    };
    let share = entry
        .progress
        .filter(|(_, total)| *total > 0)
        .map(|(done, total)| format!("{}%", done * 100 / total));

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(10.)
        .padding(Gaps::new(0., 8., 0., 4.))
        .child(
            rect()
                .padding(Gaps::new(2., 0., 0., 0.))
                .child(Icon::new(icon).size(15.).color(color)),
        )
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(2.)
                .child(
                    label()
                        .text(entry.title.clone())
                        .font_size(text_size(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_primary()),
                )
                .maybe_child((!entry.body.is_empty()).then(|| {
                    label()
                        .text(entry.body.clone())
                        .font_size(text_size(12.5))
                        .max_lines(2)
                        .text_overflow(TextOverflow::Ellipsis)
                        .color(colors::fg_secondary())
                })),
        )
        .child(
            label()
                .text(share.unwrap_or_else(|| relative_time(entry.created_at)))
                .font_size(text_size(12.))
                .color(colors::fg_secondary()),
        )
}

fn technical(lines: &Arc<Vec<Arc<str>>>) -> impl IntoElement {
    if lines.is_empty() {
        return hint(t("oneclient.app.home.activity.no_output")).into_element();
    }
    let from = lines.len().saturating_sub(SHOWN_LINES);
    let mut text = String::new();
    for line in &lines[from..] {
        text.push_str(line);
        text.push('\n');
    }
    ScrollArea::new()
        .height(Size::px(BODY_HEIGHT_PX))
        .stick_bottom(true)
        .child(
            label()
                .text(text)
                .font_family(theme::mono_font())
                .font_size(text_size(11.5))
                .color(colors::fg_secondary()),
        )
        .into_element()
}
