use freya::prelude::*;
use oneclient_core::snowball::admin::{AdminAction, LONGEST_MUTE_MINUTES, MAX_ANNOUNCEMENT_LENGTH};
use oneclient_core::snowball::chat;

use super::{Confirm, FIELD_WIDTH_PX, Notes, card, heading, quiet};
use crate::components::{Button, Dropdown, TextInput};
use crate::i18n::{t, tf};

const MUTES: [u32; 5] = [10, 30, 60, 360, LONGEST_MUTE_MINUTES];

fn mute_label(minutes: u32) -> String {
    match minutes {
        60 => t("oneclient.app.admin.mute.hour").to_string(),
        LONGEST_MUTE_MINUTES => t("oneclient.app.admin.mute.day").to_string(),
        minutes if minutes > 60 => tf("oneclient.app.admin.mute.hours", &[&(minutes / 60)]),
        minutes => tf("oneclient.app.admin.mute.minutes", &[&minutes]),
    }
}

/// Announcements, muting and clearing the chat
#[derive(PartialEq)]
pub struct Talk {
    pub notes: Notes,
    pub announcement: Option<String>,
    pub announces: bool,
    pub moderates: bool,
}

impl Component for Talk {
    fn render(&self) -> impl IntoElement {
        let notes = self.notes;
        let mut text = use_state(|| self.announcement.clone().unwrap_or_default());
        let name = use_state(String::new);
        let mut minutes = use_state(|| MUTES[0]);
        let mut clearing = use_state(|| false);

        let post = move || {
            let text = text.peek().clone();
            notes.follow(|| chat::room().announce(Some(&text)));
        };
        let announcement = self.announces.then(|| {
            card()
                .child(heading(t("oneclient.app.admin.announce.title")))
                .child(quiet(t("oneclient.app.admin.announce.body")))
                .child(
                    TextInput::new(text)
                        .placeholder(t("oneclient.app.admin.announce.placeholder"))
                        .on_validate(|validator: InputValidator| {
                            let length = validator.text().encode_utf16().count();
                            validator.set_valid(length <= MAX_ANNOUNCEMENT_LENGTH);
                        })
                        .on_submit(move |_| post()),
                )
                .child(
                    rect()
                        .horizontal()
                        .spacing(8.)
                        .child(
                            Button::new()
                                .primary()
                                .on_press(move |_| post())
                                .text(t("oneclient.app.admin.announce.post")),
                        )
                        .child(
                            Button::new()
                                .secondary()
                                .enabled(self.announcement.is_some())
                                .on_press(move |_| {
                                    text.set(String::new());
                                    notes.follow(|| chat::room().announce(None));
                                })
                                .text(t("oneclient.app.admin.announce.clear")),
                        ),
                )
        });

        let mute = self.moderates.then(|| {
            card()
                .child(heading(t("oneclient.app.admin.mute.title")))
                .child(quiet(t("oneclient.app.admin.mute.body")))
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .cross_align(Alignment::Center)
                        .spacing(8.)
                        .child(
                            rect().width(Size::px(FIELD_WIDTH_PX * 0.7)).child(
                                TextInput::new(name)
                                    .placeholder(t("oneclient.app.admin.name.placeholder")),
                            ),
                        )
                        .child(
                            Dropdown::new(
                                mute_label(minutes()),
                                MUTES.into_iter().map(mute_label).collect(),
                            )
                            .outlined()
                            .width(Size::px(130.))
                            .height(Size::px(34.))
                            .on_select(move |index: usize| minutes.set(MUTES[index])),
                        )
                        .child(
                            Button::new()
                                .primary()
                                .on_press(move |_| {
                                    let minutes = minutes();
                                    notes.find(name.peek().clone(), move |uuid, _| {
                                        notes.act(AdminAction::Mute { uuid, minutes });
                                    });
                                })
                                .text(t("oneclient.app.admin.mute.action")),
                        )
                        .child(
                            Button::new()
                                .secondary()
                                .on_press(move |_| {
                                    notes.find(name.peek().clone(), move |uuid, _| {
                                        notes.act(AdminAction::Unmute { uuid });
                                    });
                                })
                                .text(t("oneclient.app.admin.mute.undo")),
                        ),
                )
        });

        let clear = self.moderates.then(|| {
            card()
                .horizontal()
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .vertical()
                        .width(Size::flex(1.0))
                        .spacing(4.)
                        .child(heading(t("oneclient.app.admin.clear.title")))
                        .child(quiet(t("oneclient.app.admin.clear.body"))),
                )
                .child(
                    Button::new()
                        .danger()
                        .on_press(move |_| clearing.set(true))
                        .text(t("oneclient.app.admin.clear.action")),
                )
        });

        rect()
            .vertical()
            .width(Size::fill())
            .spacing(12.)
            .maybe_child(announcement)
            .maybe_child(mute)
            .maybe_child(clear)
            .maybe_child(clearing().then(|| Confirm {
                title: t("oneclient.app.admin.clear.confirm.title").to_string(),
                body: t("oneclient.app.admin.clear.confirm.body").to_string(),
                action: t("oneclient.app.admin.clear.action"),
                on_confirm: EventHandler::new(move |()| notes.act(AdminAction::Clear)),
                on_close: EventHandler::new(move |()| clearing.set(false)),
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mute_reads_as_a_length_of_its_own() {
        let labels: std::collections::HashSet<_> = MUTES.into_iter().map(mute_label).collect();
        assert_eq!(labels.len(), MUTES.len());
    }
}
