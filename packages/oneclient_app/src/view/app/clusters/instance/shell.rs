use freya::prelude::*;

use super::banner::{Banner, banner};
use crate::components::{Button, OverlayPopup, ScrollArea, Spinner};
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

const DIALOG_WIDTH: f32 = 860.;
const DIALOG_HEIGHT: f32 = 690.;
pub const PANE_PADDING: f32 = 24.;

pub struct Shell {
    pub banner: Banner,
    pub title: String,
    pub subtitle: String,
    pub body: Element,
    pub scrolls_itself: bool,
    pub note: String,
    pub secondary_label: String,
    pub primary_label: String,
    pub primary_enabled: bool,
    pub primary_busy: bool,
    pub on_close: EventHandler<()>,
    pub on_secondary: EventHandler<()>,
    pub on_primary: EventHandler<()>,
}

pub fn shell(parts: Shell) -> Element {
    let Shell {
        banner: about,
        title,
        subtitle,
        body,
        scrolls_itself,
        note,
        secondary_label,
        primary_label,
        primary_enabled,
        primary_busy,
        on_close,
        on_secondary,
        on_primary,
    } = parts;

    let close_scrim = on_close.clone();

    OverlayPopup::new()
        .on_close(move |()| close_scrim.call(()))
        .child(
            rect()
                .width(Size::window_percent(100.))
                .height(Size::window_percent(100.))
                .center()
                .child(
                    rect()
                        .vertical()
                        .width(Size::px(DIALOG_WIDTH))
                        .height(Size::px(DIALOG_HEIGHT))
                        .max_width(Size::window_percent(94.))
                        .max_height(Size::window_percent(92.))
                        .content(Content::Flex)
                        .corner_radius(rounded(22.))
                        .overflow(Overflow::Clip)
                        .background(colors::page_elevated())
                        .border(border_all_color(1., colors::glass_rim()))
                        .child(banner(about, on_close))
                        .child(header(title, subtitle))
                        .child(if scrolls_itself {
                            rect()
                                .key("body-fixed")
                                .width(Size::fill())
                                .height(Size::flex(1.0))
                                .padding(Gaps::new(0., PANE_PADDING, 8., PANE_PADDING))
                                .child(body)
                                .into_element()
                        } else {
                            rect()
                                .key("body-scroll")
                                .width(Size::fill())
                                .height(Size::flex(1.0))
                                .child(
                                    ScrollArea::new()
                                        .width(Size::fill())
                                        .height(Size::fill())
                                        .padding(Gaps::new(0., PANE_PADDING, 8., PANE_PADDING))
                                        .scrollbar_gutter(true)
                                        .child(body),
                                )
                                .into_element()
                        })
                        .child(footer(
                            note,
                            secondary_label,
                            primary_label,
                            primary_enabled && !primary_busy,
                            primary_busy,
                            on_secondary,
                            on_primary,
                        )),
                ),
        )
        .into_element()
}

fn header(title: String, subtitle: String) -> Element {
    rect()
        .vertical()
        .width(Size::fill())
        .spacing(3.)
        .padding(Gaps::new(18., PANE_PADDING, 14., PANE_PADDING))
        .child(
            label()
                .text(title)
                .font_size(text_size(18.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_strong()),
        )
        .child(
            label()
                .text(subtitle)
                .font_size(text_size(13.))
                .line_height(1.35)
                .color(colors::fg_secondary()),
        )
        .into_element()
}

fn footer(
    note: String,
    secondary_label: String,
    primary_label: String,
    primary_enabled: bool,
    primary_busy: bool,
    on_secondary: EventHandler<()>,
    on_primary: EventHandler<()>,
) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(20.)
        .padding(Gaps::new(16., PANE_PADDING, 16., PANE_PADDING))
        .child(
            label()
                .text(note)
                .width(Size::flex(1.0))
                .font_size(text_size(12.))
                .line_height(1.35)
                .max_lines(2)
                .color(colors::fg_secondary()),
        )
        .child(
            rect()
                .horizontal()
                .spacing(10.)
                .cross_align(Alignment::Center)
                .child(
                    Button::new()
                        .ghost()
                        .on_press(move |_| on_secondary.call(()))
                        .text(secondary_label),
                )
                .child(
                    Button::new()
                        .primary()
                        .enabled(primary_enabled)
                        .on_press(move |_| {
                            if primary_enabled {
                                on_primary.call(());
                            }
                        })
                        .maybe_child(primary_busy.then(|| Spinner::new(14.)))
                        .text(primary_label),
                ),
        )
        .into_element()
}
