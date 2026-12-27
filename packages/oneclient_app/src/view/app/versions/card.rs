use freya::prelude::*;

use crate::components::{Icon, IconType, VersionPicture};
use crate::i18n::{t, tf};
use crate::motion::{Spring, use_spring};
use crate::sound::{self, Sound};
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;
use crate::version_library::glow_of;

/// Every nested element is drawn a level above the one it is in, so the words have to clear the
/// ones the picture is made of
const WORDS_LAYER: i16 = 10;
const RADIUS_PX: f32 = 16.;

/// How much a card grows as it lifts, how far its picture leans in, and how far it gives when pressed
const LIFT: f32 = 0.035;
const LEAN: f32 = 0.05;
const GIVE: f32 = 0.035;

/// One Minecraft version, standing on the picture of its update
#[derive(PartialEq)]
pub(super) struct Card {
    pub version: String,
    pub name: Option<&'static str>,
    pub art: String,
    pub width: f32,
    pub ready: bool,
    pub selected: bool,
    pub picked: State<Option<String>>,
}

impl Component for Card {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let mut pressing = use_state(|| false);
        let a11y_id = use_a11y();
        let by_keyboard = use_focus(a11y_id)() == Focus::Keyboard;

        let raised = hovering() || by_keyboard;
        let lift = use_spring(if raised { 1. } else { 0. }, Spring::LIFT);
        let press = use_spring(if pressing() { 1. } else { 0. }, Spring::PRESS);

        let glow = glow_of(&self.version);
        let ring = if self.selected || by_keyboard {
            border_all_color(2.5, colors::brand())
        } else {
            border_all_color(1., Color::WHITE.with_a(faint(26. + 60. * lift)))
        };

        let version = self.version.clone();
        let selected = self.selected;
        let mut picked = self.picked;

        rect()
            .width(Size::fill())
            .height(Size::fill())
            // Above its neighbours and their words, so its glow falls on them and not under them
            .layer(Layer::Relative(if lift > 0.02 {
                2 * WORDS_LAYER
            } else {
                1
            }))
            .corner_radius(rounded(RADIUS_PX))
            .scale((1. + LIFT * lift) * (1. - GIVE * press))
            .shadow(Shadow::from((
                0.,
                4. + 8. * lift,
                14. + 22. * lift.max(0.),
                0.,
                Color::BLACK.with_a(faint(46. + 24. * lift)),
            )))
            .maybe(lift > 0.02, |el| {
                el.shadow(Shadow::from((
                    0.,
                    6.,
                    40.,
                    2.,
                    glow.with_a(faint(150. * lift)),
                )))
            })
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.spoken())
            .cursor(CursorIcon::Pointer)
            .on_pointer_enter(move |_| {
                hovering.set(true);
                sound::play(Sound::Hover);
            })
            .on_pointer_leave(move |_| {
                hovering.set(false);
                pressing.set(false);
            })
            .on_pointer_down(move |_| pressing.set(true))
            .on_global_pointer_up(move |_| pressing.set_if_modified(false))
            .on_press(move |_| {
                if !selected {
                    sound::play(Sound::Switch);
                    picked.set(Some(version.clone()));
                }
            })
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .corner_radius(rounded(RADIUS_PX))
                    .overflow(Overflow::Clip)
                    // Stands in until the picture is there
                    .background(glow.with_a(90))
                    .child(
                        rect()
                            .position(Position::new_absolute().top(0.).left(0.))
                            .width(Size::fill())
                            .height(Size::fill())
                            .scale(1. + LEAN * lift)
                            .child(VersionPicture {
                                path: self.art.clone(),
                                width: self.width,
                            }),
                    )
                    .maybe_child(self.ready.then(ready_mark))
                    .child(
                        rect()
                            .position(Position::new_absolute().top(0.).left(0.))
                            .width(Size::fill())
                            .height(Size::fill())
                            .layer(Layer::Relative(WORDS_LAYER + 1))
                            .interactive(false)
                            .corner_radius(rounded(RADIUS_PX))
                            .border(ring.alignment(BorderAlignment::Inner)),
                    )
                    // Last, since it fills the space the others only float over
                    .child(self.words()),
            )
    }
}

impl Card {
    fn spoken(&self) -> String {
        let name = match self.name {
            Some(name) => format!("{}, {name}", self.version),
            None => self.version.clone(),
        };
        if self.ready {
            tf("oneclient.app.versions.card_ready", &[&name])
        } else {
            name
        }
    }

    fn words(&self) -> impl IntoElement {
        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .layer(Layer::Relative(WORDS_LAYER))
            .main_align(Alignment::End)
            .padding(Gaps::new(0., 14., 13., 14.))
            .spacing(1.)
            .background(
                LinearGradient::new()
                    .stop((Color::from_argb(0, 6, 9, 14), 45.))
                    .stop((Color::from_argb(150, 6, 9, 14), 72.))
                    .stop((Color::from_argb(222, 6, 9, 14), 100.)),
            )
            .child(
                label()
                    .text(self.version.clone())
                    .font_size(text_size(25.))
                    .font_weight(FontWeight::BOLD)
                    .line_height(1.15)
                    .max_lines(1)
                    .color(colors::on_media()),
            )
            .maybe_child(self.name.map(|name| {
                label()
                    .text(name)
                    .font_size(text_size(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis)
                    .color(colors::on_media().with_a(214))
            }))
    }
}

/// Says there is an instance on this version
fn ready_mark() -> impl IntoElement {
    rect()
        .position(Position::new_absolute().top(10.).right(10.))
        .layer(Layer::Relative(WORDS_LAYER))
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(4.)
        .padding(Gaps::new(4., 9., 4., 6.))
        .corner_radius(rounded(11.))
        .background(Color::from_argb(170, 8, 13, 20))
        .child(
            Icon::new(IconType::Check)
                .size(12.)
                .color(colors::on_media()),
        )
        .child(
            label()
                .text(t("oneclient.app.versions.ready"))
                .font_size(text_size(11.5))
                .font_weight(FontWeight::MEDIUM)
                .color(colors::on_media()),
        )
}

fn faint(alpha: f32) -> u8 {
    alpha.clamp(0., 255.) as u8
}
