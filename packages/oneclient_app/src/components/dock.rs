use freya::prelude::*;

use crate::theme::{PAGE_PADDING_PX, colors, rounded};
use crate::ui::border_all_color;

pub const DOCK_HEIGHT_PX: f32 = 80.;
/// How far the dock stands off the bottom of the page
pub const DOCK_INSET_PX: f32 = 20.;
/// Every nested element is drawn a level above the one it is in, so this has to clear the words
/// deep inside a card
const DOCK_LAYER: i16 = 64;

/// The bar at the bottom of a page of cards, about the picked one
pub fn dock() -> Rect {
    rect()
        .horizontal()
        .width(Size::fill())
        .height(Size::px(DOCK_HEIGHT_PX))
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(14.)
        .padding(Gaps::new(10., 16., 10., 10.))
        .corner_radius(rounded(20.))
        // Solid, since cards slide under it
        .background(colors::page_elevated())
        .border(border_all_color(1., colors::glass_rim()))
        .shadow(Shadow::from((
            0.,
            10.,
            34.,
            0.,
            Color::from_argb(90, 0, 0, 0),
        )))
}

/// Where the dock goes on a page `width` wide between its margins
pub fn dock_place(width: f32) -> Rect {
    rect()
        .position(
            Position::new_absolute()
                .left(PAGE_PADDING_PX)
                .right(PAGE_PADDING_PX)
                .bottom(DOCK_INSET_PX),
        )
        .width(Size::px(width))
        .layer(Layer::Relative(DOCK_LAYER))
}

/// The room around cards that scroll under the dock. It is inside the scrolled area, so a lifted
/// card's glow isn't cut off
pub fn dock_room() -> Gaps {
    Gaps::new(
        18.,
        PAGE_PADDING_PX,
        DOCK_HEIGHT_PX / 2. + 24.,
        PAGE_PADDING_PX,
    )
}

/// The cards' area ends behind the dock, so they slide under it and none show below
pub fn behind_dock() -> Gaps {
    Gaps::new(0., 0., DOCK_INSET_PX + DOCK_HEIGHT_PX / 2., 0.)
}
