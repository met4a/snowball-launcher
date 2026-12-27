use freya::prelude::*;

use super::{brand, window_controls};
use crate::theme::{self, colors};

#[derive(PartialEq)]
pub struct OnboardingNavbar;

impl Component for OnboardingNavbar {
    fn render(&self) -> impl IntoElement {
        rect()
            .width(Size::fill())
            .height(Size::px(theme::NAVBAR_HEIGHT_PX))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new_symmetric(0., 24.))
                    .spacing(18.)
                    .child(window_controls())
                    .child(brand(true, colors::fg_primary())),
            )
            .child(
                rect()
                    .window_drag()
                    .width(Size::window_percent(100.))
                    .height(Size::px(theme::NAVBAR_HEIGHT_PX))
                    .position(Position::new_absolute().top(0.).left(0.).right(0.)),
            )
    }
}
