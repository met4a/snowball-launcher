use freya::prelude::*;

use crate::components::{IconType, toggle};
use crate::hooks::{use_dispatch, use_onboarding_selection, use_settings_snapshot};
use crate::i18n::t;
use crate::motion::system_motion_is_reduced;
use crate::routes::Route;
use crate::view::app::settings::appearance_picker::{section, style_picker, theme_mode_picker};
use crate::view::app::settings::settings_row;
use crate::view::onboarding::{
    Step, StepBody, onboarding_dense, onboarding_nav, onboarding_step, use_offers_extras,
};

#[derive(PartialEq)]
pub struct OnboardingPreferences;

impl Component for OnboardingPreferences {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings_snapshot().settings;
        let dispatch = use_dispatch();
        let mut reduce_motion = use_onboarding_selection().reduce_motion;
        let has_extras = use_offers_extras();

        let animations_on = use_state({
            let v = settings.animates(system_motion_is_reduced());
            move || v
        });
        use_side_effect(move || {
            reduce_motion.set_if_modified(!*animations_on.read());
        });

        let parallax_on = use_state({
            let v = settings.dynamic_background_enabled;
            move || v
        });

        let mut first = use_state(|| true);
        let persist = dispatch.clone();
        use_side_effect(move || {
            let parallax = *parallax_on.read();
            let animations = *animations_on.read();
            if *first.peek() {
                first.set(false);
                return;
            }
            persist.edit_settings(|settings| {
                settings.dynamic_background_enabled = parallax;
                settings.set_animates(animations, system_motion_is_reduced());
            });
        });

        let dense = onboarding_dense();

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(if dense { 12. } else { 20. })
            .child(section(
                t("oneclient.onboarding.preferences.theme"),
                theme_mode_picker(&settings.theme, &dispatch),
            ))
            .child(section(
                t("oneclient.onboarding.preferences.style"),
                style_picker(&settings.theme, dense, false),
            ))
            .child(section(
                t("oneclient.onboarding.preferences.motion"),
                rect()
                    .vertical()
                    .width(Size::fill())
                    .spacing(8.)
                    .child(settings_row(
                        IconType::Play,
                        t("oneclient.onboarding.preferences.animations.title"),
                        t("oneclient.onboarding.preferences.animations.description"),
                        toggle(animations_on),
                    ))
                    .child(settings_row(
                        IconType::Eye,
                        t("oneclient.onboarding.preferences.parallax.title"),
                        t("oneclient.onboarding.preferences.parallax.description"),
                        toggle(parallax_on),
                    )),
            ))
            .into_element();

        onboarding_step(Step {
            icon: IconType::OnboardingPreferences,
            title: t("oneclient.onboarding.preferences.title").to_string(),
            subtitle: t("oneclient.onboarding.preferences.subtitle").to_string(),
            body: StepBody::Column(content),
            foot: onboarding_nav(
                Some(if has_extras {
                    Route::OnboardingBundles {}
                } else {
                    Route::OnboardingBundlePicker {}
                }),
                Route::OnboardingSummary {},
                true,
            ),
        })
    }
}
