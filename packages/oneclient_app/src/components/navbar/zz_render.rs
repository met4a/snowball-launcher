use super::*;
use freya_testing::TestingRunner;
use std::collections::HashMap;
use std::time::Duration;

fn sheet() -> impl IntoElement {
    rect()
        .width(Size::fill()).height(Size::fill())
        .background(colors::page()).color(colors::fg_primary())
        .child(OnboardingNavbar)
        .child(rect().horizontal().children([
            IconType::OnboardingAccount, IconType::OnboardingFolder, IconType::OnboardingTerms, IconType::OnboardingMigration,
        ].map(|i| Icon::new(i).size(240.).into_element())))
        .child(rect().horizontal().children([
            IconType::OnboardingLanguage, IconType::OnboardingPreferences, IconType::OnboardingComplete, IconType::IconLogo,
        ].map(|i| Icon::new(i).size(240.).into_element())))
        .child(rect().horizontal().spacing(12.).cross_align(Alignment::Center).children([
            IconType::WindowClose, IconType::WindowMinimize, IconType::WindowZoom, IconType::WindowCloseHover,
            IconType::WindowMinimizeHover, IconType::WindowZoomHover, IconType::WindowInactive,
        ].map(|i| Icon::new(i).size(56.).into_element())).child(Icon::new(IconType::IconLogo).size(24.)).child(theme::snowball(96.)).child(theme::wordmark(186., 40., colors::fg_primary())))
}

#[tokio::test]
async fn draw() {
    let out = std::env::var("SHEET_DIR").unwrap();
    for (hover, name) in [(false, "idle"), (true, "hover")] {
        let (mut test, ()) = TestingRunner::new(sheet, Size2D::new(1000., 700.), |_| {}, 1.25);
        let fonts = theme::load_fonts();
        test.set_fonts(fonts.iter().map(|(n, b)| (n.as_ref(), b.as_ref())).collect::<HashMap<_, _>>());
        test.set_default_fonts(&[theme::DEFAULT_FONT.into()]);
        test.sync_and_update();
        if hover { test.move_cursor((36., 40.)); }
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            test.poll(Duration::from_millis(5), Duration::from_millis(20));
            test.sync_and_update();
        }
        test.render_to_file(format!("{out}/render-{name}.png"));
    }
}
