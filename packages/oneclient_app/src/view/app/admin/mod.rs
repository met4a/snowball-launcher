//! The staff tools. The page shows what the chat server lets the account do, and the server checks
//! every action again

mod capes;
mod features;
mod people;
mod ranks;
mod reports;
mod talk;

use std::time::Duration;

use freya::prelude::*;
use oneclient_core::snowball::admin::{
    self, ANNOUNCE, AdminAction, AdminDesk, MODERATE_CHAT, REVIEW_CAPES, SEE_PEOPLE, SORT_BUGS,
    SWITCH_FEATURES,
};
use oneclient_core::snowball::chat::{self, ChatStatus, Rank};

use crate::components::{
    Button, OVERLAY_BASE_LEVEL, OverlayPopup, ScrollArea, Segment, SegmentedControl, Spinner,
};
use crate::hooks::{join_chat, rejoin_chat, use_chat_room};
use crate::i18n::{t, tf};
use crate::theme::{PAGE_PADDING_PX, colors, rounded, text_size};
use crate::ui::{border_all_color, relative_secs};

use super::chat_room::rank_color;

/// How long the server gets to answer before the page says that it did not
const PATIENCE: Duration = Duration::from_secs(6);
const CONFIRM_WIDTH_PX: f32 = 420.;
const FIELD_WIDTH_PX: f32 = 360.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Chat,
    Ranks,
    People,
    Bugs,
    Capes,
    Features,
}

impl Tab {
    const ALL: [Self; 6] = [
        Self::Chat,
        Self::Ranks,
        Self::People,
        Self::Bugs,
        Self::Capes,
        Self::Features,
    ];

    fn allowed(self, desk: &AdminDesk) -> bool {
        match self {
            Self::Chat => desk.can(MODERATE_CHAT) || desk.can(ANNOUNCE),
            Self::Ranks | Self::People => desk.can(SEE_PEOPLE),
            Self::Bugs => desk.can(SORT_BUGS),
            Self::Capes => desk.can(REVIEW_CAPES),
            Self::Features => desk.can(SWITCH_FEATURES),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Chat => t("oneclient.app.admin.tab.chat"),
            Self::Ranks => t("oneclient.app.admin.tab.ranks"),
            Self::People => t("oneclient.app.admin.tab.people"),
            Self::Bugs => t("oneclient.app.admin.tab.bugs"),
            Self::Capes => t("oneclient.app.admin.tab.capes"),
            Self::Features => t("oneclient.app.admin.tab.features"),
        }
    }

    /// The list the server has to send before there is anything to show
    fn list(self) -> Option<AdminAction> {
        match self {
            Self::Chat | Self::Features => None,
            Self::Ranks => Some(AdminAction::Ranked),
            Self::People => Some(AdminAction::People),
            Self::Bugs => Some(AdminAction::Bugs),
            Self::Capes => Some(AdminAction::Capes),
        }
    }
}

/// The line under the tabs, shared by everything on the page
#[derive(Clone, Copy, PartialEq)]
struct Notes(State<Option<Note>>);

#[derive(Clone, PartialEq, Debug)]
enum Note {
    Busy(String),
    /// Waiting for an answer newer than this one
    Sent(u64),
    Problem(String),
}

impl Notes {
    fn act(self, action: AdminAction) {
        self.follow(|| chat::room().admin(&action));
    }

    fn follow(self, send: impl FnOnce() -> Result<(), String>) {
        let after = chat::room().snapshot().admin.answer.number;
        self.set(match send() {
            Ok(()) => Note::Sent(after),
            Err(reason) => Note::Problem(reason),
        });
    }

    fn set(self, note: Note) {
        let mut state = self.0;
        state.set(Some(note));
    }

    /// Asks Mojang who is meant, then hands over the account id and the name
    fn find(self, typed: String, then: impl FnOnce(String, String) + 'static) {
        let Ok(state) = crate::launcher::state() else {
            return;
        };
        self.set(Note::Busy(tf("oneclient.app.admin.looking", &[&typed])));
        spawn(async move {
            let found =
                crate::launcher::off_ui(async move { admin::find_player(&state, &typed).await })
                    .await;
            match found {
                Ok((uuid, name)) => then(uuid, name),
                Err(reason) => self.set(Note::Problem(reason)),
            }
        });
    }
}

/// What the line says, and whether that is good news. `None` while something is still going on
fn line_of(note: &Note, desk: &AdminDesk) -> Option<(String, Option<bool>)> {
    let answer = &desk.answer;
    match note {
        Note::Busy(text) => Some((text.clone(), None)),
        Note::Problem(reason) => Some((reason.clone(), Some(false))),
        Note::Sent(after) if answer.number > *after => {
            (!answer.message.is_empty()).then(|| (answer.message.clone(), Some(answer.ok)))
        }
        Note::Sent(_) => Some((t("oneclient.app.admin.sending").to_string(), None)),
    }
}

#[derive(PartialEq)]
pub struct Admin;

impl Component for Admin {
    fn render(&self) -> impl IntoElement {
        use_hook(join_chat);
        let room = use_chat_room();
        let room = room.read();
        let desk = &room.admin;
        let online = room.status == ChatStatus::Online;
        let mut tab = use_state(|| Tab::Chat);
        let mut note = use_state(|| None::<Note>);

        let allowed: Vec<Tab> = Tab::ALL
            .into_iter()
            .filter(|tab| tab.allowed(desk))
            .collect();
        // A rank that cannot use the tab lands on the first one it can
        let current = allowed
            .iter()
            .copied()
            .find(|allowed| *allowed == tab())
            .or(allowed.first().copied());
        use_side_effect_with_deps(&(current, online), move |(current, online)| {
            let Some(current) = *current else { return };
            tab.set_if_modified(current);
            note.set_if_modified(None);
            if let Some(list) = current.list()
                && *online
            {
                let _ = chat::room().admin(&list);
            }
        });

        // A server too old to answer is called out instead of passing silently
        use_side_effect_with_deps(&*note.read(), move |sent| {
            if let Some(Note::Sent(after)) = *sent {
                spawn(async move {
                    tokio::time::sleep(PATIENCE).await;
                    let unanswered = chat::room().snapshot().admin.answer.number <= after;
                    if unanswered && *note.peek() == Some(Note::Sent(after)) {
                        note.set(Some(Note::Problem(
                            t("oneclient.app.admin.unconfirmed").to_string(),
                        )));
                    }
                });
            }
        });

        let subtitle = if online {
            tf("oneclient.app.admin.subtitle", &[&room.online])
        } else {
            t("oneclient.app.chat.connecting").to_string()
        };
        let header = rect()
            .vertical()
            .width(Size::fill())
            .spacing(2.)
            .child(
                label()
                    .text(t("oneclient.app.admin.title"))
                    .font_size(text_size(26.))
                    .font_weight(FontWeight::BOLD)
                    .color(colors::fg_strong()),
            )
            .child(
                label()
                    .text(subtitle)
                    .font_size(text_size(14.))
                    .color(colors::fg_secondary()),
            );

        let page = rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .spacing(14.)
            .padding(Gaps::new(6., PAGE_PADDING_PX, 0., PAGE_PADDING_PX))
            .child(header);

        let Some(current) = current else {
            return page
                .child(no_tools(&room.status, !desk.permissions.is_empty()))
                .into_element();
        };

        let notes = Notes(note);
        let section = match current {
            Tab::Chat => talk::Talk {
                notes,
                announcement: room.announcement.clone(),
                announces: desk.can(ANNOUNCE),
                moderates: desk.can(MODERATE_CHAT),
            }
            .into_element(),
            Tab::Ranks => ranks::Ranks {
                notes,
                desk: desk.clone(),
            }
            .into_element(),
            Tab::People => people::People {
                notes,
                desk: desk.clone(),
            }
            .into_element(),
            Tab::Bugs => reports::Reports {
                notes,
                bugs: desk.bugs.clone(),
            }
            .into_element(),
            Tab::Capes => capes::Capes {
                notes,
                capes: desk.capes.clone(),
            }
            .into_element(),
            Tab::Features => features::Features {
                notes,
                flags: desk.flags.clone(),
            }
            .into_element(),
        };
        let line = note
            .read()
            .as_ref()
            .and_then(|note| line_of(note, desk))
            .map(|(text, good)| {
                label()
                    .text(text)
                    .font_size(text_size(13.))
                    .color(match good {
                        Some(true) => colors::success(),
                        Some(false) => colors::danger(),
                        None => colors::fg_secondary(),
                    })
            });

        page.child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(14.)
                .child(
                    SegmentedControl::new(tab).segments(
                        allowed
                            .iter()
                            .map(|tab| Segment::new(*tab).label(tab.label())),
                    ),
                )
                .child(
                    rect()
                        .width(Size::flex(1.0))
                        .a11y_role(AccessibilityRole::Status)
                        .maybe_child(line),
                ),
        )
        .child(
            rect().width(Size::fill()).height(Size::flex(1.0)).child(
                ScrollArea::new()
                    .width(Size::fill())
                    .height(Size::fill())
                    // Clear of the scrollbar
                    .padding(Gaps::new(0., 14., PAGE_PADDING_PX, 0.))
                    .child(section),
            ),
        )
        .into_element()
    }
}

fn no_tools(status: &ChatStatus, confirmed: bool) -> impl IntoElement {
    let (text, retry) = match status {
        ChatStatus::Failed(reason) => (reason.clone(), true),
        ChatStatus::Online if confirmed => (t("oneclient.app.admin.not_staff").to_string(), false),
        _ => (String::new(), false),
    };
    rect()
        .vertical()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .center()
        .spacing(16.)
        .maybe_child(text.is_empty().then(|| Spinner::new(24.)))
        .maybe_child((!text.is_empty()).then(|| {
            label()
                .text(text)
                .max_width(Size::px(420.))
                .text_align(TextAlign::Center)
                .font_size(text_size(14.))
                .color(colors::fg_primary())
        }))
        .maybe_child(retry.then(|| {
            Button::new()
                .primary()
                .on_press(|_| rejoin_chat())
                .text(t("oneclient.app.chat.retry"))
        }))
}

fn card() -> Rect {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(12.)
        .padding(Gaps::new_all(16.))
        .corner_radius(rounded(14.))
        .background(colors::glass())
        .border(border_all_color(1., colors::glass_rim()))
}

fn heading(text: &'static str) -> impl IntoElement {
    label()
        .text(text)
        .font_size(text_size(15.))
        .font_weight(FontWeight::SEMI_BOLD)
        .color(colors::fg_strong())
}

fn quiet(text: impl Into<String>) -> Label {
    label()
        .text(text.into())
        .font_size(text_size(12.5))
        .color(colors::fg_secondary())
}

/// A name over a quieter line, taking what the buttons beside it leave
fn about(name: impl IntoElement, detail: String) -> impl IntoElement {
    rect()
        .vertical()
        .width(Size::flex(1.0))
        .spacing(2.)
        .child(name)
        .child(
            quiet(detail)
                .max_lines(1)
                .text_overflow(TextOverflow::Ellipsis),
        )
}

fn name_and_rank(name: &str, rank: Rank) -> impl IntoElement {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(7.)
        .child(
            label()
                .text(name.to_string())
                .font_size(text_size(14.))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::fg_primary()),
        )
        .maybe_child((rank != Rank::Snowball).then(|| rank_name(rank)))
}

fn rank_title(rank: Rank) -> &'static str {
    rank.label().unwrap_or("Snowball")
}

fn rank_name(rank: Rank) -> impl IntoElement {
    label()
        .text(rank_title(rank))
        .font_size(text_size(12.5))
        .font_weight(FontWeight::MEDIUM)
        .color(colors::readable(rank_color(rank)))
}

/// A list that has not arrived yet, or that has nothing in it
fn empty_list(loaded: bool, text: &'static str) -> Element {
    card()
        .center()
        .padding(Gaps::new_all(32.))
        .child(if loaded {
            quiet(text).text_align(TextAlign::Center).into_element()
        } else {
            Spinner::new(22.).into_element()
        })
        .into_element()
}

/// Times from the server are milliseconds since 1970
fn ago(at: u64) -> String {
    let now = chrono::Utc::now().timestamp_millis().max(0) as u64;
    relative_secs(now.saturating_sub(at) / 1000)
}

#[derive(PartialEq)]
struct Confirm {
    title: String,
    body: String,
    action: &'static str,
    on_confirm: EventHandler<()>,
    on_close: EventHandler<()>,
}

impl Component for Confirm {
    fn render(&self) -> impl IntoElement {
        let (scrim, cancel, close) = (
            self.on_close.clone(),
            self.on_close.clone(),
            self.on_close.clone(),
        );
        let confirm = self.on_confirm.clone();

        OverlayPopup::new()
            .overlay_level(OVERLAY_BASE_LEVEL + 3)
            .on_close(move |()| scrim.call(()))
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(CONFIRM_WIDTH_PX))
                            .max_width(Size::window_percent(92.))
                            .spacing(12.)
                            .padding(Gaps::new_all(20.))
                            .corner_radius(rounded(16.))
                            .background(colors::page_elevated())
                            .border(border_all_color(1., colors::component_border()))
                            .child(
                                label()
                                    .text(self.title.clone())
                                    .font_size(text_size(18.))
                                    .font_weight(FontWeight::SEMI_BOLD)
                                    .color(colors::fg_strong()),
                            )
                            .child(
                                label()
                                    .text(self.body.clone())
                                    .font_size(text_size(13.5))
                                    .color(colors::fg_secondary()),
                            )
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .main_align(Alignment::End)
                                    .spacing(8.)
                                    .child(
                                        Button::new()
                                            .secondary()
                                            .on_press(move |_| cancel.call(()))
                                            .text(t("oneclient.common.cancel")),
                                    )
                                    .child(
                                        Button::new()
                                            .danger()
                                            .on_press(move |_| {
                                                confirm.call(());
                                                close.call(());
                                            })
                                            .text(self.action),
                                    ),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk(permissions: &[&str]) -> AdminDesk {
        let mut desk = AdminDesk::default();
        desk.permissions = permissions.iter().map(|p| p.to_string()).collect();
        desk
    }

    #[test]
    fn a_rank_sees_only_its_own_tabs() {
        let tabs = |permissions: &[&str]| {
            let desk = desk(permissions);
            Tab::ALL
                .into_iter()
                .filter(|tab| tab.allowed(&desk))
                .collect::<Vec<_>>()
        };
        assert!(tabs(&["base", "bugs.report"]).is_empty());
        assert_eq!(tabs(&["bugs.triage"]), [Tab::Bugs]);
        assert_eq!(tabs(&["everything"]), Tab::ALL);
    }

    #[test]
    fn nothing_says_done_before_the_server_did() {
        let mut desk = desk(&["everything"]);
        let good = |desk: &AdminDesk, note: &Note| line_of(note, desk).and_then(|(_, good)| good);

        assert_eq!(good(&desk, &Note::Sent(0)), None);
        assert!(line_of(&Note::Sent(0), &desk).is_some());

        desk.answer.number = 1;
        desk.answer.ok = false;
        desk.answer.message = "Your rank cannot do that.".into();
        assert_eq!(good(&desk, &Note::Sent(0)), Some(false));
        // The next action does not show the answer to the one before
        assert_eq!(good(&desk, &Note::Sent(1)), None);
    }
}
