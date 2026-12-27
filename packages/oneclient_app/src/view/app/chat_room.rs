use chrono::{DateTime, Local, Utc};
use freya::prelude::*;
use oneclient_core::snowball::chat::{self, ChatMessage, ChatStatus, MAX_MESSAGE_LENGTH, Rank};

use crate::components::{
    Avatar, Button, Icon, IconType, OverlayPopup, ScrollArea, Spinner, TextInput,
    use_microsoft_login,
};
use crate::hooks::{
    join_chat, rejoin_chat, try_default_account, use_chat_room, use_current_account,
};
use crate::i18n::{t, tf};
use crate::theme::{PAGE_PADDING_PX, colors, rounded, text_size};
use crate::ui::border_all_color;

const AVATAR_PX: f32 = 28.;
const REPORT_WIDTH_PX: f32 = 480.;

/// Everyone who plays with Snowball, in one room
#[derive(PartialEq)]
pub struct Chat;

impl Component for Chat {
    fn render(&self) -> impl IntoElement {
        use_hook(join_chat);
        let room = use_chat_room();
        let room = room.read();
        let draft = use_state(String::new);
        let problem = use_state(|| None::<String>);
        let mut reporting = use_state(|| false);
        let online = room.status == ChatStatus::Online;

        let status = match &room.status {
            ChatStatus::Online if room.online == 1 => {
                t("oneclient.app.chat.online.one").to_string()
            }
            ChatStatus::Online => tf("oneclient.app.chat.online.other", &[&room.online]),
            ChatStatus::Connecting => t("oneclient.app.chat.connecting").to_string(),
            ChatStatus::Offline | ChatStatus::Failed(_) => {
                t("oneclient.app.chat.offline").to_string()
            }
        };

        let conversation = match &room.status {
            ChatStatus::Failed(reason) => NotConnected {
                reason: reason.clone(),
            }
            .into_element(),
            _ if !room.messages.is_empty() => ScrollArea::new()
                .height(Size::fill())
                .stick_bottom(true)
                .padding(Gaps::new_all(16.))
                .spacing(12.)
                .children(
                    room.messages
                        .iter()
                        .map(|message| message_row(message).into_element()),
                )
                .into_element(),
            ChatStatus::Online => centered(
                label()
                    .text(t("oneclient.app.chat.empty"))
                    .font_size(text_size(14.))
                    .color(colors::fg_secondary()),
            )
            .into_element(),
            _ => centered(Spinner::new(24.)).into_element(),
        };

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .spacing(14.)
            .padding(Gaps::new(
                6.,
                PAGE_PADDING_PX,
                PAGE_PADDING_PX,
                PAGE_PADDING_PX,
            ))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .child(
                        rect()
                            .vertical()
                            .width(Size::flex(1.0))
                            .spacing(2.)
                            .child(
                                label()
                                    .text(t("oneclient.app.chat.title"))
                                    .font_size(text_size(26.))
                                    .font_weight(FontWeight::BOLD)
                                    .color(colors::fg_strong()),
                            )
                            .child(
                                label()
                                    .text(status)
                                    .font_size(text_size(14.))
                                    .color(colors::fg_secondary()),
                            ),
                    )
                    .child(
                        Button::new()
                            .secondary()
                            .enabled(online)
                            .on_press(move |_| reporting.set(true))
                            .text(t("oneclient.app.chat.report")),
                    ),
            )
            .maybe_child(room.announcement.clone().map(|text| {
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new_symmetric(12., 16.))
                    .corner_radius(rounded(12.))
                    .background(colors::glass())
                    .border(border_all_color(1., colors::glass_rim()))
                    .child(
                        label()
                            .text(text)
                            .font_size(text_size(13.5))
                            .color(colors::fg_primary()),
                    )
            }))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .corner_radius(rounded(16.))
                    .background(colors::glass())
                    .border(border_all_color(1., colors::glass_rim()))
                    .overflow(Overflow::Clip)
                    .child(conversation),
            )
            .child(composer(draft, problem, online))
            .maybe_child(reporting().then(|| {
                BugReport {
                    on_close: EventHandler::new(move |()| reporting.set(false)),
                }
                .into_element()
            }))
    }
}

fn centered(child: impl IntoElement) -> impl IntoElement {
    rect()
        .width(Size::fill())
        .height(Size::fill())
        .center()
        .child(child)
}

/// Why the room is closed, with the one thing that opens it: signing in, or trying again
#[derive(PartialEq)]
struct NotConnected {
    reason: String,
}

impl Component for NotConnected {
    fn render(&self) -> impl IntoElement {
        let msa = use_microsoft_login();
        let account = try_default_account(&use_current_account())
            .filter(|account| !account.is_offline() && !account.needs_sign_in())
            .map(|account| account.id);
        let mut refused = use_state(|| account);
        use_side_effect_with_deps(&account, move |account| {
            if account.is_some() && *refused.peek() != *account {
                refused.set(*account);
                rejoin_chat();
            }
        });

        let action = if account.is_some() {
            Button::new()
                .primary()
                .on_press(|_| rejoin_chat())
                .text(t("oneclient.app.chat.retry"))
        } else {
            let sign_in = msa.clone();
            Button::new()
                .primary()
                .enabled(!msa.pending)
                .on_press(move |_| sign_in.start())
                .text(t("oneclient.app.chat.accounts"))
        };

        centered(
            rect()
                .vertical()
                .max_width(Size::px(420.))
                .cross_align(Alignment::Center)
                .spacing(16.)
                .child(
                    label()
                        .text(self.reason.clone())
                        .text_align(TextAlign::Center)
                        .font_size(text_size(14.))
                        .color(colors::fg_primary()),
                )
                .child(action)
                .maybe_child(msa.popup()),
        )
    }
}

/// The name colours Snowball+ can pick
fn name_color(message: &ChatMessage) -> Color {
    match message.colour.as_deref() {
        Some("ice") => Color::from_rgb(0x7f, 0xcb, 0xff),
        Some("snow") => Color::from_rgb(0xea, 0xf6, 0xff),
        Some("mint") => Color::from_rgb(0x6f, 0xf2, 0xc8),
        Some("gold") => Color::from_rgb(0xff, 0xd1, 0x66),
        Some("ember") => Color::from_rgb(0xff, 0x8a, 0x4d),
        Some("rose") => Color::from_rgb(0xff, 0x7f, 0xb0),
        Some("violet") => Color::from_rgb(0xb7, 0x94, 0xff),
        _ => colors::fg_strong(),
    }
}

pub(super) fn rank_color(rank: Rank) -> Color {
    match rank {
        Rank::Snowball => colors::fg_secondary(),
        Rank::Plus => Color::from_rgb(0x4d, 0xa8, 0xe8),
        Rank::Tester => Color::from_rgb(0x3f, 0xb9, 0x8c),
        Rank::BugHunter => Color::from_rgb(0x8f, 0xb2, 0x3c),
        Rank::Partner => Color::from_rgb(0x9b, 0x7b, 0xe6),
        Rank::Staff => Color::from_rgb(0xe0, 0x8a, 0x3c),
        Rank::Developer => Color::from_rgb(0xd8, 0x5f, 0x8f),
        Rank::Owner => Color::from_rgb(0xd9, 0xa4, 0x2b),
    }
}

fn message_row(message: &ChatMessage) -> impl IntoElement {
    if message.system {
        return label()
            .text(message.text.clone())
            .font_size(text_size(12.5))
            .color(colors::fg_secondary())
            .into_element();
    }
    let sent = DateTime::parse_from_rfc3339(&message.at)
        .map(|at| at.with_timezone(&Utc).with_timezone(&Local))
        .map(|at| at.format("%H:%M").to_string())
        .unwrap_or_default();

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(11.)
        .child(
            Avatar::new(message.uuid.clone())
                .size(AVATAR_PX)
                .width(Size::px(AVATAR_PX))
                .height(Size::px(AVATAR_PX)),
        )
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(1.)
                .child(
                    rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(7.)
                        .child(
                            label()
                                .text(message.name.clone())
                                .font_size(text_size(13.5))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(colors::readable(name_color(message))),
                        )
                        .maybe_child(message.rank.label().map(|name| {
                            label()
                                .text(name)
                                .font_size(text_size(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .color(colors::readable(rank_color(message.rank)))
                        }))
                        .child(
                            label()
                                .text(sent)
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        ),
                )
                .child(
                    label()
                        .text(message.text.clone())
                        .font_size(text_size(14.))
                        .color(colors::fg_primary()),
                ),
        )
        .into_element()
}

fn composer(
    draft: State<String>,
    mut problem: State<Option<String>>,
    online: bool,
) -> impl IntoElement {
    let mut send = move || {
        let mut draft = draft;
        let text = draft.peek().clone();
        if text.trim().is_empty() {
            return;
        }
        match chat::room().send(&text) {
            Ok(()) => {
                draft.set(String::new());
                problem.set_if_modified(None);
            }
            Err(reason) => problem.set_if_modified(Some(reason)),
        }
    };

    rect()
        .vertical()
        .width(Size::fill())
        .spacing(6.)
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(8.)
                .child(
                    rect().width(Size::flex(1.0)).child(
                        TextInput::new(draft)
                            .enabled(online)
                            .placeholder(t("oneclient.app.chat.placeholder"))
                            .on_validate(|validator: InputValidator| {
                                let fits =
                                    validator.text().encode_utf16().count() <= MAX_MESSAGE_LENGTH;
                                validator.set_valid(fits);
                            })
                            .on_submit(move |_| send()),
                    ),
                )
                .child(
                    Button::new()
                        .primary()
                        .icon()
                        .enabled(online)
                        .tooltip(t("oneclient.app.chat.send"))
                        .on_press(move |_| send())
                        .child(Icon::new(IconType::Send01).size(16.)),
                ),
        )
        .maybe_child(problem.read().clone().map(|reason| {
            label()
                .text(reason)
                .font_size(text_size(12.5))
                .color(colors::danger())
        }))
}

#[derive(PartialEq)]
struct BugReport {
    on_close: EventHandler<()>,
}

impl Component for BugReport {
    fn render(&self) -> impl IntoElement {
        let title = use_state(String::new);
        let detail = use_state(String::new);
        let mut problem = use_state(|| None::<String>);

        let on_close = self.on_close.clone();
        let scrim_close = self.on_close.clone();
        let cancel = self.on_close.clone();

        OverlayPopup::new()
            .on_close(move |()| scrim_close.call(()))
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(REPORT_WIDTH_PX))
                            .max_width(Size::window_percent(92.))
                            .spacing(12.)
                            .padding(Gaps::new_all(20.))
                            .corner_radius(rounded(16.))
                            .background(colors::page_elevated())
                            .border(border_all_color(1., colors::component_border()))
                            .child(
                                label()
                                    .text(t("oneclient.app.chat.report"))
                                    .font_size(text_size(18.))
                                    .font_weight(FontWeight::SEMI_BOLD)
                                    .color(colors::fg_strong()),
                            )
                            .child(
                                label()
                                    .text(t("oneclient.app.chat.report.body"))
                                    .font_size(text_size(13.5))
                                    .color(colors::fg_secondary()),
                            )
                            .child(
                                TextInput::new(title)
                                    .placeholder(t("oneclient.app.chat.report.title")),
                            )
                            .child(
                                TextInput::new(detail)
                                    .multiline(true)
                                    .auto_grow(180.)
                                    .placeholder(t("oneclient.app.chat.report.detail")),
                            )
                            .maybe_child(problem.read().clone().map(|reason| {
                                label()
                                    .text(reason)
                                    .font_size(text_size(12.5))
                                    .color(colors::danger())
                            }))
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
                                            .text(t("oneclient.app.chat.report.cancel")),
                                    )
                                    .child(
                                        Button::new()
                                            .primary()
                                            .on_press(move |_| {
                                                match chat::room()
                                                    .report_bug(&title.peek(), &detail.peek())
                                                {
                                                    Ok(()) => on_close.call(()),
                                                    Err(reason) => problem.set(Some(reason)),
                                                }
                                            })
                                            .text(t("oneclient.app.chat.report.send")),
                                    ),
                            ),
                    ),
            )
    }
}
