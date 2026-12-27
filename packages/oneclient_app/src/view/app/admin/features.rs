use std::collections::BTreeMap;

use freya::prelude::*;
use oneclient_core::snowball::admin::AdminAction;

use super::{FIELD_WIDTH_PX, Note, Notes, about, card, heading, quiet};
use crate::components::{Button, TextInput, toggle_controlled};
use crate::i18n::t;
use crate::theme::{colors, text_size};

const KNOWN: [&str; 4] = ["chat", "bug_reports", "snowball_plus", "beta"];

fn feature_label(key: &str) -> String {
    match key {
        "chat" => t("oneclient.app.admin.features.chat").to_string(),
        "bug_reports" => t("oneclient.app.admin.features.bug_reports").to_string(),
        "snowball_plus" => t("oneclient.app.admin.features.snowball_plus").to_string(),
        "beta" => t("oneclient.app.admin.features.beta").to_string(),
        other => other.to_string(),
    }
}

/// The known features first, then whatever else the server has. One it never heard of is on
fn switches(flags: &BTreeMap<String, bool>) -> Vec<(String, bool)> {
    let known = KNOWN
        .into_iter()
        .map(|key| (key.to_string(), flags.get(key).copied().unwrap_or(true)));
    let others = flags
        .iter()
        .filter(|(key, _)| !KNOWN.contains(&key.as_str()))
        .map(|(key, on)| (key.clone(), *on));
    known.chain(others).collect()
}

/// Turns a feature on or off for everyone
#[derive(PartialEq)]
pub struct Features {
    pub notes: Notes,
    pub flags: BTreeMap<String, bool>,
}

impl Component for Features {
    fn render(&self) -> impl IntoElement {
        let notes = self.notes;
        let mut added = use_state(String::new);
        let mut add = move || {
            let key = added.peek().trim().to_string();
            if key.is_empty() {
                notes.set(Note::Problem(
                    t("oneclient.app.admin.features.add.empty").to_string(),
                ));
                return;
            }
            notes.act(AdminAction::Flag { key, value: true });
            added.set(String::new());
        };

        rect()
            .vertical()
            .width(Size::fill())
            .spacing(12.)
            .child(
                card().children(switches(&self.flags).into_iter().map(|(key, on)| {
                    let name = label()
                        .text(feature_label(&key))
                        .font_size(text_size(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_primary());
                    let state = if on {
                        t("oneclient.app.admin.features.on")
                    } else {
                        t("oneclient.app.admin.features.off")
                    };
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .cross_align(Alignment::Center)
                        .spacing(12.)
                        .child(about(name, state.to_string()))
                        .child(toggle_controlled(
                            on,
                            EventHandler::new(move |()| {
                                notes.act(AdminAction::Flag {
                                    key: key.clone(),
                                    value: !on,
                                });
                            }),
                        ))
                        .into_element()
                })),
            )
            .child(
                card()
                    .child(heading(t("oneclient.app.admin.features.add")))
                    .child(quiet(t("oneclient.app.admin.features.add.body")))
                    .child(
                        rect()
                            .horizontal()
                            .cross_align(Alignment::Center)
                            .spacing(8.)
                            .child(
                                rect().width(Size::px(FIELD_WIDTH_PX)).child(
                                    TextInput::new(added)
                                        .placeholder("another_feature_key")
                                        .on_submit(move |_| add()),
                                ),
                            )
                            .child(
                                Button::new()
                                    .secondary()
                                    .on_press(move |_| add())
                                    .text(t("oneclient.app.admin.features.add.action")),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feature_is_on_until_it_was_switched_off() {
        let flags = BTreeMap::from([("beta".to_string(), false), ("zoom".to_string(), true)]);
        let switches = switches(&flags);
        assert_eq!(switches[0], ("chat".to_string(), true));
        assert_eq!(switches[3], ("beta".to_string(), false));
        assert_eq!(switches[4], ("zoom".to_string(), true));
        assert_eq!(switches.len(), 5);
    }
}
