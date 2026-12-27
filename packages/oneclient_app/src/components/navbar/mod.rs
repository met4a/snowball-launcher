mod onboarding_navbar;
mod sidebar;

pub use onboarding_navbar::OnboardingNavbar;
pub(crate) use sidebar::{row_of, sidebar_pane};
pub use sidebar::{Sidebar, beside_account_row, beside_bell, sidebar_width};

use freya::prelude::*;

use crate::components::tooltip::{TooltipPlacement, use_tooltip_anchor};
use crate::components::{Button, Icon, IconType};
use crate::i18n::t;
use crate::theme::{self, colors};

const BRAND_MARK_PX: f32 = 36.;

pub(crate) fn navbar_button(foreground: Option<Color>) -> Button {
    Button::new()
        .ghost()
        .foreground(foreground)
        .icon()
        .width(Size::px(36.))
        .height(Size::px(36.))
}

/// The snowball and its name. Narrow windows keep the snowball alone
pub(super) fn brand(show_name: bool, foreground: Color) -> impl IntoElement {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(10.)
        .child(theme::snowball(BRAND_MARK_PX))
        .maybe(show_name, |el| {
            el.child(theme::wordmark(102., 22., foreground))
        })
}

pub fn window_controls() -> impl IntoElement {
    window_controls_with(close_launcher)
}

pub(crate) fn close_launcher() {
    crate::platform::close();
}

pub fn window_controls_with(on_close: fn()) -> impl IntoElement {
    WindowControls {
        on_close: EventHandler::new(move |()| on_close()),
    }
}

/// Close, minimize and zoom, in that order at the left of the window. Pointing at any of them
/// reveals all three symbols, and they lose their colour while another window is in front
#[derive(PartialEq)]
struct WindowControls {
    on_close: EventHandler<()>,
}

impl Component for WindowControls {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let focused = *Platform::get().current_window().is_app_focused.read();

        let pick = |idle: IconType, hovered: IconType| {
            if hovering() {
                hovered
            } else if focused {
                idle
            } else {
                IconType::WindowInactive
            }
        };

        rect()
            .horizontal()
            .cross_align(Alignment::Center)
            .layer(Layer::OverlayLevel(15))
            .on_pointer_enter(move |_| hovering.set(true))
            .on_pointer_leave(move |_| hovering.set(false))
            .child(WindowButton {
                icon: pick(IconType::WindowClose, IconType::WindowCloseHover),
                name: t("oneclient.common.close"),
                on_press: self.on_close.clone(),
            })
            .child(WindowButton {
                icon: pick(IconType::WindowMinimize, IconType::WindowMinimizeHover),
                name: t("oneclient.components.navbar.minimize"),
                on_press: EventHandler::new(|()| {
                    Platform::get().with_window(Platform::window_id(), |win| {
                        win.set_minimized(true);
                    });
                }),
            })
            .child(WindowButton {
                icon: pick(IconType::WindowZoom, IconType::WindowZoomHover),
                name: t("oneclient.components.navbar.maximize"),
                on_press: EventHandler::new(|()| {
                    Platform::get().with_window(Platform::window_id(), |win| {
                        win.set_maximized(!win.is_maximized());
                    });
                }),
            })
    }
}

#[derive(PartialEq)]
struct WindowButton {
    icon: IconType,
    name: &'static str,
    on_press: EventHandler<()>,
}

impl Component for WindowButton {
    fn render(&self) -> impl IntoElement {
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let tooltip = use_tooltip_anchor(Some(self.name.into()), TooltipPlacement::Bottom);
        let on_press = self.on_press.clone();

        let ring = if focus() == Focus::Keyboard {
            colors::fg_strong()
        } else {
            Color::TRANSPARENT
        };

        // The target is larger than the button so the three touch and there is no dead gap
        tooltip.attach(
            rect()
                .width(Size::px(24.))
                .height(Size::px(32.))
                .center()
                .a11y_id(a11y_id)
                .a11y_focusable(true)
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(self.name)
                .on_press(move |_| on_press.call(()))
                .child(
                    rect()
                        .width(Size::px(20.))
                        .height(Size::px(20.))
                        .center()
                        .corner_radius(10.)
                        .border(
                            Border::new()
                                .fill(ring)
                                .width(1.5)
                                .alignment(BorderAlignment::Inner),
                        )
                        .child(Icon::new(self.icon).size(14.)),
                ),
        )
    }
}
