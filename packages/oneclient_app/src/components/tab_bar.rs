use freya::prelude::*;

use crate::components::{Marker, Places, use_places};
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

const TAB_HEIGHT_PX: f32 = 32.;
const TAB_RADIUS_PX: f32 = 10.;
const SPACING_PX: f32 = 4.;

#[derive(PartialEq)]
pub struct TabItem {
    label: String,
    active: bool,
    count: Option<String>,
    accent: Option<Color>,
    on_press: Option<EventHandler<Event<PressEventData>>>,
}

impl TabItem {
    pub fn new(label: impl Into<String>, active: bool) -> Self {
        Self {
            label: label.into(),
            active,
            count: None,
            accent: None,
            on_press: None,
        }
    }

    #[allow(dead_code)]
    pub fn count_text(mut self, text: impl Into<String>) -> Self {
        self.count = Some(text.into());
        self
    }

    pub fn accent(mut self, color: Color) -> Self {
        self.accent = Some(color);
        self
    }

    pub fn on_press(mut self, handler: impl Into<EventHandler<Event<PressEventData>>>) -> Self {
        self.on_press = Some(handler.into());
        self
    }
}

#[derive(PartialEq)]
pub struct TabBar {
    tabs: Vec<TabItem>,
    width: Size,
    font_size: f32,
}

impl Default for TabBar {
    fn default() -> Self {
        Self::new()
    }
}

impl TabBar {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            width: Size::fill(),
            font_size: 13.,
        }
    }

    pub fn tabs(mut self, tabs: impl IntoIterator<Item = TabItem>) -> Self {
        self.tabs = tabs.into_iter().collect();
        self
    }

    pub fn width(mut self, width: Size) -> Self {
        self.width = width;
        self
    }

    pub fn font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }
}

fn tab_label(text: &str, font_size: f32, active: bool, accent: Option<Color>) -> impl IntoElement {
    const ACTIVE_WEIGHT: FontWeight = FontWeight::MEDIUM;

    rect()
        .center()
        .content(Content::Fit)
        .child(
            label()
                .text(text.to_string())
                .font_size(text_size(font_size))
                .font_weight(ACTIVE_WEIGHT)
                .max_lines(1)
                .color(Color::TRANSPARENT)
                .text_align(TextAlign::Center),
        )
        .child(
            rect()
                .position(
                    Position::new_absolute()
                        .top(0.)
                        .left(0.)
                        .right(0.)
                        .bottom(0.),
                )
                .center()
                .child(
                    label()
                        .text(text.to_string())
                        .font_size(text_size(font_size))
                        .font_weight(if active {
                            ACTIVE_WEIGHT
                        } else {
                            FontWeight::NORMAL
                        })
                        .max_lines(1)
                        .color(accent.unwrap_or(if active {
                            colors::fg_primary()
                        } else {
                            colors::fg_secondary()
                        }))
                        .text_align(TextAlign::Center),
                ),
        )
}

fn count_pill(count: &str, font_size: f32) -> impl IntoElement {
    rect()
        .center()
        .padding(Gaps::new_symmetric(1., 6.))
        .corner_radius(rounded(10.))
        .background(colors::component_bg())
        .child(
            label()
                .text(count.to_string())
                .font_size(text_size((font_size - 3.).max(8.)))
                .color(colors::fg_secondary()),
        )
}

impl Component for TabBar {
    fn render(&self) -> impl IntoElement {
        let places = use_places();
        let font_size = self.font_size;
        let selected = self.tabs.iter().position(|tab| tab.active);

        let content = if self.width == Size::auto() {
            Content::Normal
        } else {
            Content::Fit
        };

        rect()
            .horizontal()
            .width(self.width.clone())
            .height(Size::px(TAB_HEIGHT_PX))
            .spacing(SPACING_PX)
            .cross_align(Alignment::Center)
            .content(content)
            .child(Marker {
                places,
                selected,
                direction: Direction::Horizontal,
                color: selected
                    .and_then(|index| self.tabs[index].accent)
                    .map_or_else(colors::component_bg_pressed, |accent| accent.with_a(48)),
                radius: rounded(TAB_RADIUS_PX),
            })
            .children(self.tabs.iter().enumerate().map(|(index, tab)| {
                TabButton {
                    label: tab.label.clone(),
                    active: tab.active,
                    count: tab.count.clone(),
                    accent: tab.accent,
                    font_size,
                    on_press: tab.on_press.clone(),
                    index,
                    places,
                }
                .into_element()
            }))
    }
}

#[derive(PartialEq)]
struct TabButton {
    label: String,
    active: bool,
    count: Option<String>,
    accent: Option<Color>,
    font_size: f32,
    on_press: Option<EventHandler<Event<PressEventData>>>,
    index: usize,
    places: Places,
}

impl Component for TabButton {
    fn render(&self) -> impl IntoElement {
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);

        let active = self.active;
        let font_size = self.font_size;
        let focused = focus().is_focused();

        // The mark behind the active tab glides there from the last one
        let mut el = rect()
            .horizontal()
            .height(Size::px(TAB_HEIGHT_PX))
            .content(Content::Fit)
            .cross_align(Alignment::Center)
            .spacing(6.)
            .padding(Gaps::new_symmetric(0., 12.))
            .corner_radius(rounded(TAB_RADIUS_PX))
            .on_sized(self.places.item(self.index))
            .maybe(focused, |el| {
                el.border(border_all_color(1., colors::brand()).alignment(BorderAlignment::Inner))
            })
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .cursor(CursorIcon::Pointer);

        if let Some(handler) = self.on_press.clone() {
            el = el.on_press(move |e| {
                crate::sound::play(crate::sound::Sound::Click);
                handler.call(e);
            });
        }

        el.child(tab_label(&self.label, font_size, active, self.accent))
            .maybe_child(
                self.count
                    .as_ref()
                    .map(|c| count_pill(c, font_size).into_element()),
            )
    }
}
