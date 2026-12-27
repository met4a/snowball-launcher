use bytes::Bytes;
use freya::animation::*;
use freya::engine::prelude::{SkRRect, SkRect};
use freya::prelude::*;
use freya::query::QueryStateData;
use freya::router::*;

use crate::Route;
use crate::components::Button;
use crate::components::{
    ART_PREVIEW_EDGE, CodeBlock, CrashDialog, DynamicArt, FileDropOverlay, Icon, IconType,
    OverlayPopup, Sidebar, accept_drop, bundled_art, copy_button, sidebar_pane,
};
use crate::i18n::{t, tf};
use crate::layout::AnimatedAppOutlet;
use crate::layout::scene::{Scene, paint_tint};
use crate::motion::{Spring, use_spring};
use crate::use_settings_snapshot;
use oneclient_core::clusters::Cluster;
use oneclient_core::images::BACKGROUND_IMAGE_EDGE;
use oneclient_db::models::ClusterId;

use crate::components::upload_mclogs::use_mclogs_feedback;
use crate::hooks::{
    ActiveClusterState, BROWSER_COMPAT_DEFAULT, BrowserCompatState, BrowserStateStore,
    BrowserTypeState, DataPackWorldState, use_active_cluster_id, use_clusters, use_dispatch,
    use_follow_opened, use_game_snapshot, use_launcher, use_provide_active_cluster,
    use_provide_browser_compat, use_provide_browser_state, use_provide_browser_type,
    use_provide_datapack_world, use_splash, use_upload_log,
};
use crate::theme::{colors, rounded, text_size};
use crate::utils::home_cluster;
use oneclient_events::LaunchStage;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use tokio::sync::Notify;

/// Opens whatever page the file named by `SNOWBALL_DEV_ROUTE` holds, so screens can be checked
/// without clicking through them
#[cfg(debug_assertions)]
pub(super) fn follow_dev_route() {
    let Some(file) = std::env::var_os("SNOWBALL_DEV_ROUTE") else {
        return;
    };
    let router = RouterContext::get();
    spawn(async move {
        let mut last = String::new();
        loop {
            if let Ok(route) = std::fs::read_to_string(&file)
                && route.trim() != last
            {
                last = route.trim().to_owned();
                let _ = router.push(last.clone());
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    });
}

#[derive(PartialEq)]
pub struct AppShell;

impl Component for AppShell {
    fn render(&self) -> impl IntoElement {
        #[cfg(debug_assertions)]
        use_hook(follow_dev_route);
        let active_cluster = use_state(|| None::<ClusterId>);
        use_provide_active_cluster(ActiveClusterState(active_cluster));
        use_follow_opened(active_cluster, use_route::<Route>().cluster_id());

        let browser_compat = use_state(|| BROWSER_COMPAT_DEFAULT);
        use_provide_browser_compat(BrowserCompatState(browser_compat));

        let browser_state = use_state(HashMap::new);
        use_provide_browser_state(BrowserStateStore(browser_state));

        let browser_type = use_state(|| "mod".to_string());
        use_provide_browser_type(BrowserTypeState(browser_type));

        let datapack_world = use_state(HashMap::new);
        use_provide_datapack_world(DataPackWorldState(datapack_world));

        let mclogs_feedback = use_mclogs_feedback(use_upload_log());

        let dispatch = use_dispatch();

        // `FileDrop` bubbles so anything a drop zone doesn't `stop_propagation()` lands here
        let mut drop_hovering = use_state(|| false);
        let drop_pending = use_state(Vec::<PathBuf>::new);
        let dropped_modpacks = use_state(Vec::<PathBuf>::new);

        let game = use_game_snapshot();

        let running_cluster = game
            .stages
            .iter()
            .find(|(_, s)| **s == LaunchStage::Running)
            .map(|(id, _)| *id);

        // Peeked so turning the setting back on mid-game doesn't yank the view
        let station = use_dispatch().station();
        use_side_effect_with_deps(&running_cluster, move |running| {
            let open_log = station.peek().settings.settings.open_game_log_on_launch;
            if let Some(cluster_id) = *running
                && open_log
            {
                spawn(async move {
                    let _ = RouterContext::get().push(Route::ProcessLogs { cluster_id });
                });
            }
        });

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .color(colors::fg_primary())
            .overflow(Overflow::Clip)
            .on_global_file_hover({
                let dispatch = dispatch.clone();
                move |_| {
                    dispatch.close_notification_center();
                    drop_hovering.set(true);
                }
            })
            .on_global_file_hover_cancelled(move |_| drop_hovering.set(false))
            .on_file_drop(move |e: Event<FileEventData>| {
                dispatch.close_notification_center();
                drop_hovering.set(false);
                accept_drop(&e.file_paths, drop_pending, dropped_modpacks);
            })
            .child(AppHomeBackground)
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::fill())
                    .content(Content::Flex)
                    .child(Sidebar)
                    .child(
                        rect()
                            .width(Size::flex(1.0))
                            .height(Size::fill())
                            .overflow(Overflow::Clip)
                            .child(AnimatedRouter::<Route>::new(AnimatedAppOutlet)),
                    ),
            )
            .child(FileDropOverlay {
                hovering: drop_hovering,
                pending: drop_pending,
                modpacks: dropped_modpacks,
            })
            .maybe_child(
                game.error
                    .clone()
                    .map(|message| LaunchErrorDialog { message }.into_element()),
            )
            .maybe_child(
                game.current_crash()
                    .filter(|_| game.error.is_none())
                    .map(|crash| CrashDialog { crash }.into_element()),
            )
            .maybe_child(mclogs_feedback)
    }
}

#[derive(PartialEq)]
struct LaunchErrorDialog {
    message: String,
}

impl Component for LaunchErrorDialog {
    fn render(&self) -> impl IntoElement {
        let dispatch = crate::hooks::use_dispatch();
        let close = dispatch.clone();
        let outside_close = dispatch.clone();
        let copy_dispatch = dispatch.clone();
        OverlayPopup::new()
            .on_close(move |_| close.dismiss_game_error())
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .on_press(move |_| outside_close.dismiss_game_error())
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(560.))
                            .background(colors::page_elevated())
                            .corner_radius(rounded(16.))
                            .padding(Gaps::new_all(24.))
                            .spacing(16.)
                            .border(crate::ui::border_all_color(1., colors::component_border()))
                            .on_press(|e: Event<PressEventData>| e.stop_propagation())
                            .child(
                                rect()
                                    .horizontal()
                                    .cross_align(Alignment::Center)
                                    .spacing(10.)
                                    .child(
                                        Icon::new(IconType::AlertTriangle)
                                            .size(20.)
                                            .color(colors::danger()),
                                    )
                                    .child(
                                        label()
                                            .text(t("oneclient.layout.game_error.title"))
                                            .font_size(text_size(18.))
                                            .font_weight(FontWeight::SEMI_BOLD)
                                            .color(colors::fg_primary()),
                                    ),
                            )
                            .child(
                                label()
                                    .text(t("oneclient.layout.game_error.description"))
                                    .font_size(text_size(13.))
                                    .color(colors::fg_secondary()),
                            )
                            .child(
                                CodeBlock::new(self.message.clone())
                                    .background(colors::page())
                                    .height(260.),
                            )
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .main_align(Alignment::End)
                                    .spacing(10.)
                                    .child(copy_button(
                                        self.message.clone(),
                                        t("oneclient.layout.game_error.copied"),
                                        copy_dispatch,
                                    ))
                                    .child(
                                        Button::new()
                                            .primary()
                                            .on_press(move |_| dispatch.dismiss_game_error())
                                            .text(t("oneclient.common.close")),
                                    ),
                            ),
                    ),
            )
    }
}

pub const HOME_BACKGROUND_ASSET: &str = "backgrounds/Moonrise.jpg";

/// Snowball's own scene, whatever version is picked, or the picture someone gave that instance
fn home_art(cluster: Option<&Cluster>) -> DynamicArt {
    DynamicArt::fallback()
        .cover(cluster.and_then(Cluster::cover_file))
        .max_edge(BACKGROUND_IMAGE_EDGE)
        .preview_edge(ART_PREVIEW_EDGE)
}

/// Warms the home art at the root so its three async hops overlap startup behind the
/// splash left to Home the fallback lingers on screen after the curtain lifts
#[derive(PartialEq, Clone, Copy)]
pub struct HomeArtPrefetch;

impl Component for HomeArtPrefetch {
    fn render(&self) -> impl IntoElement {
        // Before the launcher is ready every query errors and a settled error is not
        // retried until a new subscriber mounts
        if !use_launcher().ready {
            return rect().into_element();
        }
        HomeArtWarm.into_element()
    }
}

#[derive(PartialEq, Clone, Copy)]
struct HomeArtWarm;

impl Component for HomeArtWarm {
    fn render(&self) -> impl IntoElement {
        let clusters_query = use_clusters();
        let art = {
            let reader = clusters_query.read();
            let state = reader.state();
            // No active cluster this early so this picks the same one `AppHomeBackground` will
            let clusters = state.ok().map_or(&[][..], Vec::as_slice);
            home_art(home_cluster(clusters, None))
        };
        let _ = art.use_bytes();

        rect().into_element()
    }
}

#[derive(PartialEq, Clone, Copy)]
pub struct AppHomeBackground;

impl Component for AppHomeBackground {
    fn render(&self) -> impl IntoElement {
        let parallax_enabled = use_settings_snapshot().settings.dynamic_background_enabled;
        let clusters_query = use_clusters();
        let active_id = use_active_cluster_id();
        let launcher = use_launcher();
        let splash = use_splash();

        // The home view is populated once these settle which releases the splash curtain
        let clusters_settled = matches!(
            &*clusters_query.read().state(),
            QueryStateData::Settled { .. }
        );
        let home_ready = clusters_settled && !launcher.fetching;
        use_side_effect_with_deps(&home_ready, move |&ready| {
            if ready {
                let mut flag = splash.home_ready;
                if !*flag.peek() {
                    flag.set(true);
                }
            }
        });

        let art = {
            let reader = clusters_query.read();
            let state = reader.state();
            let clusters = state.ok().map_or(&[][..], Vec::as_slice);
            home_art(home_cluster(clusters, *active_id.read()))
        };

        let (_, art_bytes) = art.use_bytes();

        // Home shows the scene off. Going to any other page puts it out of focus
        let at_home = matches!(use_route::<Route>(), Route::Home {});
        let focus = use_spring(if at_home { 1. } else { 0. }, Spring::GLIDE);

        ParallaxArt {
            art_bytes,
            focus,
            parallax_enabled,
        }
        .into_element()
    }
}

/// The scene behind setup, before there is an instance to take one from
#[derive(PartialEq, Clone, Copy)]
pub struct SetupBackground;

impl Component for SetupBackground {
    fn render(&self) -> impl IntoElement {
        let parallax_enabled = use_settings_snapshot().settings.dynamic_background_enabled;
        ParallaxArt {
            art_bytes: bundled_art(),
            focus: 0.,
            parallax_enabled,
        }
    }
}

#[derive(PartialEq, Clone)]
pub struct ParallaxArt {
    pub art_bytes: Bytes,
    /// How sharp the scene is at the top of the window, from 0 for frosted all over to 1
    pub focus: f32,
    pub parallax_enabled: bool,
}

impl Component for ParallaxArt {
    fn render(&self) -> impl IntoElement {
        let mut size = use_state(|| (0f32, 0f32));
        let mut target = use_state(|| (0f32, 0f32));
        let mut current = use_state(|| (0f32, 0f32));

        let target_changed = use_hook(|| Rc::new(Notify::new()));
        let wake_animation = target_changed.clone();
        let mut anim_task = use_state(|| None::<OwnedTaskHandle>);
        use_side_effect_with_deps(&self.parallax_enabled, move |enabled| {
            if *enabled {
                let target_changed = target_changed.clone();
                let handle = spawn(async move {
                    let window = Platform::get().current_window();

                    const FRAME: std::time::Duration = std::time::Duration::from_millis(33);
                    const STEP: f32 = 0.12;
                    const SETTLE: f32 = 0.002;

                    loop {
                        let (tx, ty) = *target.peek();
                        let (cx, cy) = *current.peek();

                        let is_moving = (tx - cx).abs() > SETTLE || (ty - cy).abs() > SETTLE;
                        if !is_moving {
                            target_changed.notified().await;
                            continue;
                        }

                        current.set((cx + (tx - cx) * STEP, cy + (ty - cy) * STEP));
                        window.request_redraw();
                        tokio::time::sleep(FRAME).await;
                    }
                });
                anim_task.set(Some(handle.owned()));
            } else {
                anim_task.set(None);
                target.set((0.0, 0.0));
                current.set((0.0, 0.0));
            }
        });

        // The scene shown, and the one it is taking over from
        let mut shown = use_state(|| None::<(usize, Scene)>);
        let mut leaving = use_state(|| None::<Scene>);
        let source = self.art_bytes.as_ptr() as usize;
        if shown
            .peek()
            .as_ref()
            .is_none_or(|(from, _)| *from != source)
            && let Some(scene) = Scene::decode(&self.art_bytes)
        {
            leaving.set(shown.peek().as_ref().map(|(_, scene)| scene.clone()));
            shown.set(Some((source, scene)));
        }

        let arriving = use_animation_with_dependencies(&source, |conf, _| {
            conf.on_creation(OnCreation::Finish);
            conf.on_change(OnChange::Rerun);
            AnimNum::new(0., 1.)
                .time(620)
                .ease(Ease::Out)
                .function(Function::Cubic)
        });
        let arrived = arriving.get().value();
        if arrived >= 1. && leaving.peek().is_some() {
            leaving.set(None);
        }

        let scene = shown.peek().as_ref().map(|(_, scene)| scene.clone());
        let before = leaving.peek().clone();
        let parallax_enabled = self.parallax_enabled;
        let focus = self.focus;

        let render_cb = RenderCallback::new(move |ctx: &mut FillRenderContext| {
            let RenderTarget::Background { canvas, .. } = &ctx.target else {
                return;
            };
            let size = (ctx.size.width, ctx.size.height);
            if size.0 <= 0. || size.1 <= 0. {
                return;
            }
            let pan = if parallax_enabled {
                current()
            } else {
                (0., 0.)
            };

            let scenes = || {
                let before = before.iter().map(|scene| (scene, 1.));
                before.chain(scene.iter().map(|scene| (scene, arrived)))
            };
            for (scene, alpha) in scenes() {
                scene.paint_frost(canvas, size, pan, alpha);
            }
            paint_tint(canvas, size);
            if focus > 0. {
                let (pane, radius) = sidebar_pane(ctx.size);
                let pane = SkRect::new(pane.min_x(), pane.min_y(), pane.max_x(), pane.max_y());
                let sidebar = SkRRect::new_rect_xy(pane, radius, radius);
                for (scene, alpha) in scenes() {
                    scene.paint_sharp(canvas, size, &sidebar, pan, alpha * focus);
                }
            }
        });

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .overflow(Overflow::Clip)
            .position(Position::new_absolute())
            .background(colors::art_backdrop())
            .interactive(false)
            .on_sized(move |e: Event<SizedEventData>| {
                let (sw, sh) = (e.area.width(), e.area.height());
                let (pw, ph) = *size.peek();
                if (pw - sw).abs() > 0.5 || (ph - sh).abs() > 0.5 {
                    size.set((sw, sh));
                }
            })
            .maybe(parallax_enabled, |el| {
                el.on_capture_global_pointer_move(move |e: Event<PointerEventData>| {
                    let (sw, sh) = *size.peek();
                    if sw > 0.0 && sh > 0.0 {
                        let loc = e.global_location();
                        target.set((
                            (loc.x as f32 / sw) * 2.0 - 1.0,
                            (loc.y as f32 / sh) * 2.0 - 1.0,
                        ));
                        wake_animation.notify_one();
                    }
                })
            })
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .background(render_cb),
            )
    }
}

pub(crate) fn navigate_back(at_home: bool) {
    let router = RouterContext::get();
    if router.can_go_back() {
        router.go_back();
    } else if !at_home {
        let _ = router.push(Route::Home {});
    }
}

pub(crate) fn back_button(destination: &str) -> impl IntoElement {
    Button::new()
        .ghost()
        .small()
        .on_press(|_| {
            // Only rendered off home so the history-empty fallback is reachable
            navigate_back(false);
        })
        .child(Icon::new(IconType::ArrowLeft).size(12.))
        .text(tf("oneclient.layout.back_to", &[&destination]))
}
