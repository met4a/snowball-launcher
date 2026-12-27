use freya::prelude::*;
use oneclient_core::snowball::scan::{ScanReport, ScannedMod, Verdict, scan_cluster_mods};

use crate::components::{Button, Icon, IconType, OverlayPopup, ScrollArea, Spinner};
use crate::i18n::{t, tf};
use crate::launcher::off_ui;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;

const WIDTH_PX: f32 = 560.;
const LIST_HEIGHT_PX: f32 = 340.;

/// Reads an instance's mods for anything a mod has no business doing
#[derive(PartialEq)]
pub struct ModScanDialog {
    pub cluster_id: i64,
    pub name: String,
    pub on_close: EventHandler<()>,
}

impl Component for ModScanDialog {
    fn render(&self) -> impl IntoElement {
        let mut report = use_state(|| None::<Result<ScanReport, String>>);
        let cluster_id = self.cluster_id;
        use_hook(move || {
            spawn(async move {
                let result = off_ui(async move {
                    let state = crate::launcher::state()?;
                    scan_cluster_mods(&state, cluster_id).await
                })
                .await;
                report.set(Some(result.map_err(|err| err.to_string())));
            });
        });

        let body = match &*report.read() {
            None => rect()
                .horizontal()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .spacing(10.)
                .child(Spinner::new(16.))
                .child(text(t("oneclient.components.mod_scan.reading"), 13.5))
                .into_element(),
            Some(Err(err)) => text(
                tf("oneclient.components.mod_scan.failed", &[err]),
                13.5,
            )
            .into_element(),
            Some(Ok(report)) => results(report).into_element(),
        };

        let close = self.on_close.clone();
        let close_button = self.on_close.clone();
        OverlayPopup::new()
            .on_close(move |()| close.call(()))
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(WIDTH_PX))
                            .max_width(Size::window_percent(92.))
                            .spacing(14.)
                            .padding(Gaps::new_all(20.))
                            .corner_radius(rounded(16.))
                            .background(colors::page_elevated())
                            .border(border_all_color(1., colors::component_border()))
                            .child(
                                label()
                                    .text(tf(
                                        "oneclient.components.mod_scan.title",
                                        &[&self.name],
                                    ))
                                    .font_size(text_size(18.))
                                    .font_weight(FontWeight::SEMI_BOLD)
                                    .color(colors::fg_strong()),
                            )
                            .child(body)
                            .child(
                                rect()
                                    .width(Size::fill())
                                    .cross_align(Alignment::End)
                                    .child(
                                        Button::new()
                                            .secondary()
                                            .on_press(move |_| close_button.call(()))
                                            .text(t("oneclient.components.mod_scan.close")),
                                    ),
                            ),
                    ),
            )
    }
}

fn text(text: impl Into<std::borrow::Cow<'static, str>>, size: f32) -> Label {
    label()
        .text(text)
        .font_size(text_size(size))
        .color(colors::fg_secondary())
}

fn summary(report: &ScanReport) -> String {
    let worrying = report.count(Verdict::Dangerous) + report.count(Verdict::Suspicious);
    let known = report.count(Verdict::Known);
    let total = report.mods.len();
    match worrying {
        _ if total == 0 => t("oneclient.components.mod_scan.summary.none").to_string(),
        0 => tf(
            "oneclient.components.mod_scan.summary.clean",
            &[&total, &known],
        ),
        1 => t("oneclient.components.mod_scan.summary.one").to_string(),
        many => tf("oneclient.components.mod_scan.summary.many", &[&many]),
    }
}

fn results(report: &ScanReport) -> impl IntoElement {
    // Known files need no explaining, so only the rest is listed
    let listed: Vec<&ScannedMod> = report
        .mods
        .iter()
        .filter(|scanned| scanned.verdict != Verdict::Known)
        .collect();

    rect()
        .vertical()
        .width(Size::fill())
        .spacing(12.)
        .child(text(summary(report), 13.5).color(colors::fg_primary()))
        .maybe_child((!report.looked_up).then(|| {
            text(t("oneclient.components.mod_scan.offline"), 12.5)
        }))
        .maybe_child((!listed.is_empty()).then(|| {
            ScrollArea::new()
                .max_height(Size::px(LIST_HEIGHT_PX))
                .spacing(14.)
                .children(listed.into_iter().map(|scanned| row(scanned).into_element()))
        }))
}

fn row(scanned: &ScannedMod) -> impl IntoElement {
    let (verdict, icon, color) = match scanned.verdict {
        Verdict::Dangerous => (
            t("oneclient.components.mod_scan.verdict.dangerous"),
            IconType::AlertTriangle,
            colors::danger(),
        ),
        Verdict::Suspicious => (
            t("oneclient.components.mod_scan.verdict.suspicious"),
            IconType::AlertTriangle,
            colors::code_warn(),
        ),
        Verdict::Watch => (
            t("oneclient.components.mod_scan.verdict.watch"),
            IconType::InfoCircle,
            colors::fg_secondary(),
        ),
        Verdict::Clean | Verdict::Known => (
            t("oneclient.components.mod_scan.verdict.clean"),
            IconType::CheckCircle,
            colors::success(),
        ),
    };

    rect()
        .horizontal()
        .width(Size::fill())
        .content(Content::Flex)
        .spacing(10.)
        .child(Icon::new(icon).size(16.).color(color))
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(3.)
                .child(
                    label()
                        .text(scanned.file_name.clone())
                        .font_size(text_size(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_primary()),
                )
                .child(text(verdict, 12.5).color(color))
                .children(scanned.findings.iter().map(|finding| {
                    rect()
                        .vertical()
                        .width(Size::fill())
                        .spacing(1.)
                        .child(
                            text(format!("{}. {}", finding.title, finding.detail), 12.5)
                                .color(colors::fg_primary()),
                        )
                        .child(text(finding.place.clone(), 11.5))
                        .into_element()
                }))
                .maybe_child(
                    scanned
                        .error
                        .as_ref()
                        .map(|err| text(err.clone(), 12.5)),
                ),
        )
}
