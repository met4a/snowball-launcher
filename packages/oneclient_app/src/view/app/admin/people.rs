use freya::prelude::*;
use oneclient_core::snowball::admin::{AdminAction, AdminDesk, GIVE_RANKS, MODERATE_CHAT, Person};
use oneclient_core::snowball::chat::Rank;

use super::ranks::row;
use super::{FIELD_WIDTH_PX, Notes, about, ago, card, empty_list, name_and_rank, quiet};
use crate::components::{Button, TextInput};
use crate::i18n::{t, tf};

const SHOWN: usize = 80;
const MUTE_MINUTES: u32 = 10;

/// Everyone the server has seen, newest first
#[derive(PartialEq)]
pub struct People {
    pub notes: Notes,
    pub desk: AdminDesk,
}

fn matching<'a>(people: &'a [Person], typed: &str) -> Vec<&'a Person> {
    let typed = typed.trim().to_lowercase();
    people
        .iter()
        .filter(|person| person.name.to_lowercase().contains(&typed))
        .collect()
}

impl Component for People {
    fn render(&self) -> impl IntoElement {
        let notes = self.notes;
        let filter = use_state(String::new);
        let gives = self.desk.can(GIVE_RANKS);
        let mutes = self.desk.can(MODERATE_CHAT);

        let people = match &self.desk.people {
            Some(people) if !people.is_empty() => people,
            other => {
                return empty_list(other.is_some(), t("oneclient.app.admin.people.nobody"));
            }
        };
        let found = matching(people, &filter.read());

        rect()
            .vertical()
            .width(Size::fill())
            .spacing(12.)
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(12.)
                    .child(
                        rect().width(Size::px(FIELD_WIDTH_PX)).child(
                            TextInput::new(filter)
                                .search()
                                .placeholder(t("oneclient.app.admin.people.filter")),
                        ),
                    )
                    .child(quiet(tf(
                        "oneclient.app.admin.people.count",
                        &[&found.len(), &people.len()],
                    ))),
            )
            .child(card().children(found.into_iter().take(SHOWN).map(|person| {
                let seen = tf("oneclient.app.admin.people.seen", &[&ago(person.last)]);
                let detail = if person.muted {
                    tf("oneclient.app.admin.people.muted", &[&seen])
                } else {
                    seen
                };
                let (uuid, muted) = (person.uuid.clone(), person.muted);
                let (ranked, plain) = (person.uuid.clone(), person.rank == Rank::Snowball);
                row(
                    &person.uuid,
                    about(name_and_rank(&person.name, person.rank), detail),
                )
                .maybe_child((gives && person.rank != Rank::Owner).then(|| {
                    Button::new()
                        .secondary()
                        .small()
                        .on_press(move |_| {
                            notes.act(AdminAction::RankSet {
                                uuid: ranked.clone(),
                                rank: if plain { Rank::Plus } else { Rank::Snowball },
                            });
                        })
                        .text(if plain {
                            t("oneclient.app.admin.people.give_plus")
                        } else {
                            t("oneclient.app.admin.people.remove_rank")
                        })
                }))
                .maybe_child(mutes.then(|| {
                    Button::new()
                        .secondary()
                        .small()
                        .on_press(move |_| {
                            let uuid = uuid.clone();
                            notes.act(if muted {
                                AdminAction::Unmute { uuid }
                            } else {
                                AdminAction::Mute {
                                    uuid,
                                    minutes: MUTE_MINUTES,
                                }
                            });
                        })
                        .text(if muted {
                            t("oneclient.app.admin.mute.undo")
                        } else {
                            t("oneclient.app.admin.people.mute")
                        })
                }))
                .into_element()
            })))
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_ignores_case_and_shows_everyone_when_empty() {
        let people = ["Notch", "jeb_"].map(|name| Person {
            name: name.into(),
            ..Person::default()
        });
        assert_eq!(matching(&people, "").len(), 2);
        assert_eq!(matching(&people, " NOT ")[0].name, "Notch");
        assert!(matching(&people, "zz").is_empty());
    }
}
