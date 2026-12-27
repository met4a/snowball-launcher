use std::sync::Arc;

use freya::prelude::*;
use oneclient_core::snowball::admin::{AdminAction, BugReport, BugStatus};

use super::{Notes, about, ago, card, empty_list, quiet};
use crate::components::{Button, Dropdown};
use crate::i18n::{t, tf};
use crate::theme::{colors, text_size};

fn status_label(status: BugStatus) -> &'static str {
    match status {
        BugStatus::Open => t("oneclient.app.admin.bugs.open"),
        BugStatus::Investigating => t("oneclient.app.admin.bugs.investigating"),
        BugStatus::Fixed => t("oneclient.app.admin.bugs.fixed"),
        BugStatus::Duplicate => t("oneclient.app.admin.bugs.duplicate"),
        BugStatus::Invalid => t("oneclient.app.admin.bugs.invalid"),
    }
}

/// The versions a report came with, leaving out what the player's launcher did not say
fn setup_of(bug: &BugReport) -> String {
    [
        ("Minecraft ", &bug.minecraft),
        ("", &bug.loader),
        ("Snowball ", &bug.snowball),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(name, value)| format!("{name}{value}"))
    .collect::<Vec<_>>()
    .join(", ")
}

#[derive(PartialEq)]
pub struct Reports {
    pub notes: Notes,
    pub bugs: Option<Arc<Vec<BugReport>>>,
}

impl Component for Reports {
    fn render(&self) -> impl IntoElement {
        let notes = self.notes;
        let mut opened = use_state(|| None::<String>);
        let bugs = match &self.bugs {
            Some(bugs) if !bugs.is_empty() => bugs,
            other => return empty_list(other.is_some(), t("oneclient.app.admin.bugs.none")),
        };
        let open = bugs
            .iter()
            .filter(|bug| bug.status == BugStatus::Open)
            .count();

        rect()
            .vertical()
            .width(Size::fill())
            .spacing(12.)
            .child(quiet(tf(
                "oneclient.app.admin.bugs.count",
                &[&bugs.len(), &open],
            )))
            .children(bugs.iter().map(|bug| {
                let shown = opened.read().as_deref() == Some(bug.id.as_str());
                let (id, marked) = (bug.id.clone(), bug.id.clone());
                let at = chrono::DateTime::parse_from_rfc3339(&bug.at)
                    .map(|at| ago(at.timestamp_millis().max(0) as u64))
                    .unwrap_or_default();
                let title = label()
                    .text(bug.title.clone())
                    .font_size(text_size(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .color(colors::fg_primary());

                card()
                    .child(
                        rect()
                            .horizontal()
                            .width(Size::fill())
                            .content(Content::Flex)
                            .cross_align(Alignment::Center)
                            .spacing(8.)
                            .child(about(
                                title,
                                tf("oneclient.app.admin.bugs.by", &[&bug.by, &at]),
                            ))
                            .child(
                                Button::new()
                                    .ghost()
                                    .small()
                                    .on_press(move |_| {
                                        opened.set((!shown).then(|| id.clone()));
                                    })
                                    .text(if shown {
                                        t("oneclient.app.admin.bugs.hide")
                                    } else {
                                        t("oneclient.app.admin.bugs.details")
                                    }),
                            )
                            .child(
                                Dropdown::new(
                                    status_label(bug.status),
                                    BugStatus::ALL
                                        .into_iter()
                                        .map(|status| status_label(status).to_string())
                                        .collect(),
                                )
                                .outlined()
                                .width(Size::px(140.))
                                .height(Size::px(30.))
                                .on_select(move |index: usize| {
                                    notes.act(AdminAction::BugStatus {
                                        id: marked.clone(),
                                        status: BugStatus::ALL[index],
                                    });
                                }),
                            ),
                    )
                    .maybe_child(shown.then(|| {
                        rect()
                            .vertical()
                            .width(Size::fill())
                            .spacing(8.)
                            .child(
                                label()
                                    .text(bug.detail.clone())
                                    .font_size(text_size(13.5))
                                    .color(colors::fg_primary()),
                            )
                            .maybe_child((!bug.steps.is_empty()).then(|| {
                                quiet(tf("oneclient.app.admin.bugs.steps", &[&bug.steps]))
                            }))
                            .child(quiet(setup_of(bug)))
                    }))
                    .into_element()
            }))
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_versions_are_listed() {
        let bug = BugReport {
            minecraft: "1.21.11".into(),
            snowball: "3.0.0".into(),
            ..BugReport::default()
        };
        assert_eq!(setup_of(&bug), "Minecraft 1.21.11, Snowball 3.0.0");
        assert_eq!(setup_of(&BugReport::default()), "");
    }
}
