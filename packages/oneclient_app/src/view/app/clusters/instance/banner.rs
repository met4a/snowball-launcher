use freya::prelude::*;
use oneclient_common::domain::GameLoader;
use oneclient_common::parse_mc_version;

use super::shell::PANE_PADDING;
use crate::components::{Button, DynamicArt, Icon, IconType};
use crate::i18n::t;
use crate::theme::{colors, rounded, text_size};

const HEIGHT_PX: f32 = 168.;
const CHIP_BG: Color = Color::from_argb(46, 255, 255, 255);
/// Every nested element is drawn a level above the one it is in, so the words have to clear the
/// ones the picture is made of
const WORDS_LAYER: i16 = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Done,
    Current,
    Pending,
}

/// The picture across the top of the dialog, with the instance's name and how far it is
pub struct Banner {
    pub art: DynamicArt,
    pub title: String,
    pub subtitle: String,
    pub strip: Element,
    pub tags: Vec<String>,
}

pub fn version_art(version: Option<&str>, loader: Option<GameLoader>) -> DynamicArt {
    match version.and_then(parse_mc_version) {
        Some(parsed) => DynamicArt::for_version(parsed.major, parsed.key(), loader),
        None => DynamicArt::fallback(),
    }
}

/// One bar for each step, filled up to the current one, with what was picked below it
pub fn steps_strip(steps: Vec<(&'static str, String, StepState)>) -> Element {
    strip(
        steps
            .into_iter()
            .map(|(name, value, state)| {
                let (bar, words) = match state {
                    StepState::Done => (colors::on_media().with_a(190), 190),
                    StepState::Current => (colors::brand(), 255),
                    StepState::Pending => (colors::on_media().with_a(56), 140),
                };
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .spacing(7.)
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::px(3.))
                            .corner_radius(rounded(2.))
                            .background(bar),
                    )
                    .child(line(
                        if value.is_empty() {
                            name.to_string()
                        } else {
                            value
                        },
                        12.5,
                        FontWeight::MEDIUM,
                        words,
                    ))
                    .into_element()
            })
            .collect(),
    )
}

pub fn facts_strip(facts: Vec<(&'static str, String)>) -> Element {
    strip(
        facts
            .into_iter()
            .map(|(name, value)| {
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .spacing(1.)
                    .child(line(name.to_string(), 12., FontWeight::NORMAL, 184))
                    .child(line(value, 13.5, FontWeight::MEDIUM, 255))
                    .into_element()
            })
            .collect(),
    )
}

fn strip(cells: Vec<Element>) -> Element {
    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(10.)
        .children(cells)
        .into_element()
}

fn line(text: String, size: f32, weight: FontWeight, alpha: u8) -> Label {
    label()
        .text(text)
        .font_size(text_size(size))
        .font_weight(weight)
        .max_lines(1)
        .text_overflow(TextOverflow::Ellipsis)
        .color(colors::on_media().with_a(alpha))
}

fn chip(tag: &str) -> Element {
    rect()
        .padding(Gaps::new_symmetric(3., 9.))
        .corner_radius(rounded(10.))
        .background(CHIP_BG)
        .child(line(tag.to_string(), 11.5, FontWeight::MEDIUM, 255))
        .into_element()
}

pub fn banner(parts: Banner, on_close: EventHandler<()>) -> Element {
    let Banner {
        art,
        title,
        subtitle,
        strip,
        tags,
    } = parts;

    rect()
        .width(Size::fill())
        .height(Size::px(HEIGHT_PX))
        .overflow(Overflow::Clip)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::fill())
                .position(Position::new_absolute().top(0.).left(0.))
                .child(art),
        )
        .child(
            rect()
                .position(Position::new_absolute().top(14.).right(14.))
                .layer(Layer::Relative(WORDS_LAYER + 2))
                .corner_radius(rounded(10.))
                .background(Color::from_argb(150, 8, 13, 20))
                .child(
                    Button::new()
                        .ghost()
                        .icon()
                        .alt(t("oneclient.common.close"))
                        .on_press(move |_| on_close.call(()))
                        .child(
                            Icon::new(IconType::XClose)
                                .size(16.)
                                .color(colors::on_media()),
                        ),
                ),
        )
        .child(
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::fill())
                .layer(Layer::Relative(WORDS_LAYER))
                .main_align(Alignment::End)
                .padding(Gaps::new(16., PANE_PADDING, 16., PANE_PADDING))
                .spacing(14.)
                .background(
                    LinearGradient::new()
                        .stop((Color::from_argb(64, 6, 9, 14), 0.))
                        .stop((Color::from_argb(150, 6, 9, 14), 45.))
                        .stop((Color::from_argb(228, 6, 9, 14), 100.)),
                )
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::Flex)
                        .cross_align(Alignment::End)
                        .spacing(12.)
                        .child(
                            rect()
                                .vertical()
                                .width(Size::flex(1.0))
                                .spacing(2.)
                                .child(line(title, 26., FontWeight::BOLD, 255))
                                .child(line(subtitle, 13., FontWeight::NORMAL, 200)),
                        )
                        .children(tags.iter().take(4).map(|tag| chip(tag))),
                )
                .child(strip),
        )
        .into_element()
}
