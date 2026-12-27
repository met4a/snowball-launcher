use std::sync::Arc;

use freya::prelude::*;
use oneclient_core::snowball::admin::{AdminAction, CapeRequest, MAX_REASON_LENGTH};

use super::{FIELD_WIDTH_PX, Notes, ago, card, empty_list, quiet};
use crate::components::{Button, TextInput};
use crate::i18n::{t, tf};
use crate::theme::{colors, rounded, text_size};

const PIXEL_PX: f32 = 6.;

/// Designs waiting for a decision. Nobody wears one before it is approved
#[derive(PartialEq)]
pub struct Capes {
    pub notes: Notes,
    pub capes: Option<Arc<Vec<CapeRequest>>>,
}

impl Component for Capes {
    fn render(&self) -> impl IntoElement {
        let notes = self.notes;
        match &self.capes {
            Some(capes) if !capes.is_empty() => rect()
                .vertical()
                .width(Size::fill())
                .spacing(12.)
                .children(capes.iter().map(|cape| {
                    Request {
                        notes,
                        cape: cape.clone(),
                        key: DiffKey::None,
                    }
                    .key((cape.uuid.clone(), cape.at))
                    .into_element()
                }))
                .into_element(),
            other => empty_list(other.is_some(), t("oneclient.app.admin.capes.none")),
        }
    }
}

fn picture(frame: &[[u8; 3]]) -> impl IntoElement {
    rect()
        .vertical()
        .corner_radius(rounded(4.))
        .overflow(Overflow::Clip)
        .children(frame.chunks(CapeRequest::WIDTH).map(|line| {
            rect()
                .horizontal()
                .children(line.iter().map(|[r, g, b]| {
                    rect()
                        .width(Size::px(PIXEL_PX))
                        .height(Size::px(PIXEL_PX))
                        .background(Color::from_rgb(*r, *g, *b))
                        .into_element()
                }))
                .into_element()
        }))
}

#[derive(PartialEq)]
struct Request {
    notes: Notes,
    cape: CapeRequest,
    key: DiffKey,
}

impl KeyExt for Request {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for Request {
    fn render(&self) -> impl IntoElement {
        let notes = self.notes;
        let cape = &self.cape;
        let reason = use_state(String::new);
        let name = if cape.name.is_empty() {
            cape.uuid.clone()
        } else {
            cape.name.clone()
        };
        let sent = tf("oneclient.app.admin.capes.sent", &[&ago(cape.at)]);
        let detail = if cape.replaces {
            tf("oneclient.app.admin.capes.replaces", &[&sent])
        } else {
            sent
        };
        let decide = {
            let uuid = cape.uuid.clone();
            move |approve: bool| {
                notes.act(AdminAction::CapeReview {
                    uuid: uuid.clone(),
                    approve,
                    reason: reason.peek().trim().to_string(),
                });
            }
        };
        let deny = decide.clone();

        card()
            .horizontal()
            .content(Content::Flex)
            .spacing(16.)
            .child(
                rect().horizontal().spacing(8.).children(
                    cape.frames()
                        .iter()
                        .map(|frame| picture(frame).into_element()),
                ),
            )
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .spacing(8.)
                    .child(
                        label()
                            .text(name)
                            .font_size(text_size(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .color(colors::fg_primary()),
                    )
                    .child(quiet(detail))
                    .child(
                        rect()
                            .width(Size::fill())
                            .max_width(Size::px(FIELD_WIDTH_PX))
                            .child(
                                TextInput::new(reason)
                                    .placeholder(t("oneclient.app.admin.capes.reason"))
                                    .on_validate(|validator: InputValidator| {
                                        let length = validator.text().encode_utf16().count();
                                        validator.set_valid(length <= MAX_REASON_LENGTH);
                                    }),
                            ),
                    )
                    .child(
                        rect()
                            .horizontal()
                            .spacing(8.)
                            .child(
                                Button::new()
                                    .primary()
                                    .on_press(move |_| decide(true))
                                    .text(t("oneclient.app.admin.capes.approve")),
                            )
                            .child(
                                Button::new()
                                    .secondary()
                                    .on_press(move |_| deny(false))
                                    .text(t("oneclient.app.admin.capes.deny")),
                            ),
                    ),
            )
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
