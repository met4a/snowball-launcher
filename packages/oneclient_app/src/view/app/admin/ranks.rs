use freya::prelude::*;
use oneclient_core::snowball::admin::{AdminAction, AdminDesk, GIVE_RANKS, Lookup};
use oneclient_core::snowball::chat::Rank;

use super::{
    Confirm, FIELD_WIDTH_PX, Notes, about, ago, card, empty_list, heading, name_and_rank, quiet,
    rank_name, rank_title,
};
use crate::components::{Avatar, Button, Dropdown, TextInput};
use crate::i18n::{t, tf};
use crate::theme::text_size;

const AVATAR_PX: f32 = 32.;
const HISTORY_SHOWN: usize = 12;

/// Owner is set on the server itself, so nobody can hand it out
fn givable() -> impl Iterator<Item = Rank> {
    Rank::ALL.into_iter().filter(|rank| *rank != Rank::Owner)
}

fn abilities(rank: Rank) -> &'static str {
    match rank {
        Rank::Snowball => t("oneclient.app.admin.ability.snowball"),
        Rank::Plus => t("oneclient.app.admin.ability.plus"),
        Rank::Tester => t("oneclient.app.admin.ability.tester"),
        Rank::BugHunter => t("oneclient.app.admin.ability.bug_hunter"),
        Rank::Partner => t("oneclient.app.admin.ability.partner"),
        Rank::Staff => t("oneclient.app.admin.ability.staff"),
        Rank::Developer => t("oneclient.app.admin.ability.developer"),
        Rank::Owner => t("oneclient.app.admin.ability.owner"),
    }
}

/// Finds a player by name, shows the rank they hold and who gave it, and changes it
#[derive(PartialEq)]
pub struct Ranks {
    pub notes: Notes,
    pub desk: AdminDesk,
}

impl Component for Ranks {
    fn render(&self) -> impl IntoElement {
        let notes = self.notes;
        let gives = self.desk.can(GIVE_RANKS);
        let mut name = use_state(String::new);
        let revoking = use_state(|| None::<(String, String)>);
        let mut revoking_close = revoking;

        let find = move |typed: String| {
            notes.find(typed, move |uuid, name| {
                notes.act(AdminAction::Lookup { name, uuid });
            });
        };

        let search = card()
            .child(heading(t("oneclient.app.admin.ranks.find")))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .child(
                        rect().width(Size::px(FIELD_WIDTH_PX)).child(
                            TextInput::new(name)
                                .placeholder(t("oneclient.app.admin.name.placeholder"))
                                .on_submit(move |_| find(name.peek().clone())),
                        ),
                    )
                    .child(
                        Button::new()
                            .primary()
                            .on_press(move |_| find(name.peek().clone()))
                            .text(t("oneclient.app.admin.ranks.find.action")),
                    ),
            );

        let holders = match &self.desk.ranked {
            Some(people) if !people.is_empty() => card()
                .child(heading(t("oneclient.app.admin.ranks.holders")))
                .children(people.iter().map(|person| {
                    let given = if person.by_name.is_empty() {
                        t("oneclient.app.admin.ranks.on_server").to_string()
                    } else {
                        tf(
                            "oneclient.app.admin.ranks.given",
                            &[&person.by_name, &ago(person.at)],
                        )
                    };
                    let shown = if person.name.is_empty() {
                        person.uuid.chars().take(8).collect()
                    } else {
                        person.name.clone()
                    };
                    let changes = gives && person.rank != Rank::Owner && !person.name.is_empty();
                    let theirs = person.name.clone();
                    row(
                        &person.uuid,
                        about(name_and_rank(&shown, person.rank), given),
                    )
                    .maybe_child(changes.then(|| {
                        Button::new()
                            .secondary()
                            .small()
                            .on_press(move |_| {
                                name.set(theirs.clone());
                                find(theirs.clone());
                            })
                            .text(t("oneclient.app.admin.ranks.change"))
                    }))
                    .into_element()
                }))
                .into_element(),
            other => empty_list(other.is_some(), t("oneclient.app.admin.ranks.nobody")),
        };

        let guide = card()
            .child(heading(t("oneclient.app.admin.ranks.guide")))
            .child(quiet(t("oneclient.app.admin.ranks.guide.body")))
            .children(Rank::ALL.into_iter().map(|rank| {
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(12.)
                    .child(rect().width(Size::px(90.)).child(rank_name(rank)))
                    .child(rect().width(Size::flex(1.0)).child(quiet(abilities(rank))))
                    .into_element()
            }));

        rect()
            .vertical()
            .width(Size::fill())
            .spacing(12.)
            .child(search)
            .maybe_child(self.desk.lookup.as_ref().map(|found| {
                Found {
                    notes,
                    found: (**found).clone(),
                    gives,
                    revoking,
                    key: DiffKey::None,
                }
                // Starts over with the picker on the rank they hold now
                .key((found.uuid.clone(), found.rank.id()))
                .into_element()
            }))
            .child(holders)
            .child(guide)
            .maybe_child(revoking.read().clone().map(|(uuid, name)| Confirm {
                title: tf("oneclient.app.admin.ranks.revoke.title", &[&name]),
                body: tf("oneclient.app.admin.ranks.revoke.body", &[&name]),
                action: t("oneclient.app.admin.ranks.revoke"),
                on_confirm: EventHandler::new(move |()| {
                    notes.act(AdminAction::RankSet {
                        uuid: uuid.clone(),
                        rank: Rank::Snowball,
                    });
                }),
                on_close: EventHandler::new(move |()| revoking_close.set(None)),
            }))
    }
}

pub(super) fn row(uuid: &str, about: impl IntoElement) -> Rect {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(11.)
        .child(
            Avatar::new(uuid.to_string())
                .size(AVATAR_PX)
                .width(Size::px(AVATAR_PX))
                .height(Size::px(AVATAR_PX)),
        )
        .child(about)
}

#[derive(PartialEq)]
struct Found {
    notes: Notes,
    found: Lookup,
    gives: bool,
    revoking: State<Option<(String, String)>>,
    key: DiffKey,
}

impl KeyExt for Found {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for Found {
    fn render(&self) -> impl IntoElement {
        let notes = self.notes;
        let found = &self.found;
        let mut revoking = self.revoking;
        let mut picked = use_state(|| found.rank);
        let Some(uuid) = found.uuid.clone() else {
            return card()
                .child(quiet(tf(
                    "oneclient.app.admin.ranks.unknown",
                    &[&found.name],
                )))
                .into_element();
        };

        let given = match &found.given {
            Some(given) => tf(
                "oneclient.app.admin.ranks.given_rank",
                &[&rank_title(given.rank), &given.by_name, &ago(given.at)],
            ),
            None => t("oneclient.app.admin.ranks.never").to_string(),
        };
        let seen = match &found.seen {
            Some(seen) => tf("oneclient.app.admin.people.seen", &[&ago(seen.last)]),
            None => t("oneclient.app.admin.ranks.never_seen").to_string(),
        };

        let controls = (self.gives && found.rank != Rank::Owner).then(|| {
            let revoked = (uuid.clone(), found.name.clone());
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(8.)
                .child(
                    Dropdown::new(
                        rank_title(picked()),
                        givable().map(|rank| rank_title(rank).to_string()).collect(),
                    )
                    .outlined()
                    .width(Size::px(150.))
                    .height(Size::px(34.))
                    .on_select(move |index: usize| {
                        if let Some(rank) = givable().nth(index) {
                            picked.set(rank);
                        }
                    }),
                )
                .child(
                    Button::new()
                        .primary()
                        .enabled(picked() != found.rank)
                        .on_press(move |_| {
                            notes.act(AdminAction::RankSet {
                                uuid: uuid.clone(),
                                rank: picked(),
                            });
                        })
                        .text(t("oneclient.app.admin.ranks.set")),
                )
                .maybe_child((found.rank != Rank::Snowball).then(|| {
                    Button::new()
                        .danger()
                        .on_press(move |_| revoking.set(Some(revoked.clone())))
                        .text(t("oneclient.app.admin.ranks.revoke"))
                }))
        });

        card()
            .child(row(
                found.uuid.as_deref().unwrap_or_default(),
                about(name_and_rank(&found.name, found.rank), seen),
            ))
            .child(quiet(given))
            .maybe_child(controls)
            .maybe_child((!self.gives).then(|| quiet(t("oneclient.app.admin.ranks.only_look"))))
            .maybe_child((!found.history.is_empty()).then(|| {
                rect()
                    .vertical()
                    .width(Size::fill())
                    .spacing(6.)
                    .child(
                        label()
                            .text(t("oneclient.app.admin.ranks.history"))
                            .font_size(text_size(13.))
                            .font_weight(FontWeight::MEDIUM),
                    )
                    .children(found.history.iter().take(HISTORY_SHOWN).map(|entry| {
                        rect()
                            .horizontal()
                            .spacing(7.)
                            .cross_align(Alignment::Center)
                            .child(rank_name(entry.rank))
                            .child(quiet(tf(
                                "oneclient.app.admin.ranks.given",
                                &[&entry.by_name, &ago(entry.at)],
                            )))
                            .into_element()
                    }))
            }))
            .into_element()
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
