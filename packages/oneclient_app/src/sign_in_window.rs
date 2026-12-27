//! Microsoft's sign-in page in a window of its own. The launcher starts itself with
//! [`SIGN_IN_WINDOW_ARG`] to show it, see `oneclient_auth::window`
//!
//! The page is shown exactly as Microsoft serves it: nothing is added to it and nothing typed into it
//! is read. The window only looks at the address of each page, to stop at the one that ends the login

use std::io::{BufRead, Write};
use std::process::ExitCode;

use oneclient_auth::{SIGN_IN_WINDOW_ARG, SignInRequest};

#[must_use]
pub fn requested() -> bool {
    std::env::args().nth(1).as_deref() == Some(SIGN_IN_WINDOW_ARG)
}

pub fn run() -> ExitCode {
    let mut line = String::new();
    let request = std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(anyhow::Error::from)
        .and_then(|_| Ok(serde_json::from_str::<SignInRequest>(&line)?));

    match request.and_then(show) {
        Ok(redirect) => {
            if let Some(redirect) = redirect {
                let mut stdout = std::io::stdout();
                let _ = writeln!(stdout, "{redirect}");
                let _ = stdout.flush();
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(std::io::stderr(), "{err:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show(_request: SignInRequest) -> anyhow::Result<Option<String>> {
    anyhow::bail!("signing in with Microsoft isn't available on this system yet")
}

#[cfg(any(windows, target_os = "macos"))]
fn show(request: SignInRequest) -> anyhow::Result<Option<String>> {
    window::show(request)
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Microsoft is done and the address carries its answer
    Finish,
    Follow,
    Block,
}

fn step(url: &str, redirect_uri: &str) -> Step {
    let finished = url
        .strip_prefix(redirect_uri)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['?', '#']));
    if finished {
        Step::Finish
    } else if url.starts_with("https://") || url == "about:blank" {
        Step::Follow
    } else {
        Step::Block
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod window {
    use anyhow::Context;
    use freya::winit::application::ApplicationHandler;
    use freya::winit::dpi::{LogicalSize, PhysicalPosition};
    use freya::winit::event::WindowEvent;
    use freya::winit::event_loop::{ActiveEventLoop, EventLoop};
    use freya::winit::window::{Icon, Theme, Window, WindowId};
    use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

    use super::{SignInRequest, Step, step};

    enum Signal {
        Finished(String),
        Open(String),
    }

    struct SignIn {
        request: SignInRequest,
        context: WebContext,
        proxy: freya::winit::event_loop::EventLoopProxy<Signal>,
        // Dropped in this order: the page has to go before the window it is drawn in
        page: Option<WebView>,
        window: Option<Window>,
        outcome: anyhow::Result<Option<String>>,
    }

    pub(super) fn show(request: SignInRequest) -> anyhow::Result<Option<String>> {
        let event_loop = EventLoop::<Signal>::with_user_event()
            .build()
            .context("no window system")?;
        let mut app = SignIn {
            context: WebContext::new(Some(request.scratch_dir.clone())),
            proxy: event_loop.create_proxy(),
            request,
            page: None,
            window: None,
            outcome: Ok(None),
        };
        event_loop.run_app(&mut app)?;
        app.outcome
    }

    impl SignIn {
        fn open(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<()> {
            let size = LogicalSize::new(520., 700.);
            let window = event_loop.create_window(
                Window::default_attributes()
                    .with_title("Sign in to Snowball Client")
                    .with_inner_size(size)
                    .with_min_inner_size(LogicalSize::new(400., 500.))
                    .with_theme(Some(Theme::Light))
                    .with_window_icon(icon()),
            )?;
            if let Some(monitor) = window.current_monitor() {
                let (screen, outer) = (monitor.size(), window.outer_size());
                let origin = monitor.position();
                window.set_outer_position(PhysicalPosition::new(
                    origin.x + (screen.width.saturating_sub(outer.width) / 2) as i32,
                    origin.y + (screen.height.saturating_sub(outer.height) / 2) as i32,
                ));
            }

            let finished = self.proxy.clone();
            let opened = self.proxy.clone();
            let redirect_uri = self.request.redirect_uri.clone();
            let page = WebViewBuilder::new_with_web_context(&mut self.context)
                .with_incognito(true)
                .with_url(&self.request.url)
                .with_navigation_handler(move |url| match step(&url, &redirect_uri) {
                    Step::Finish => {
                        let _ = finished.send_event(Signal::Finished(url));
                        false
                    }
                    Step::Follow => true,
                    Step::Block => false,
                })
                // Links that ask for a window of their own, like the terms, open in this one
                .with_new_window_req_handler(move |url, _| {
                    let _ = opened.send_event(Signal::Open(url));
                    NewWindowResponse::Deny
                })
                .build(&window)
                .context("no web page engine")?;

            window.focus_window();
            let _ = page.focus();
            self.page = Some(page);
            self.window = Some(window);
            Ok(())
        }
    }

    impl ApplicationHandler<Signal> for SignIn {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_none()
                && let Err(err) = self.open(event_loop)
            {
                self.outcome = Err(err);
                event_loop.exit();
            }
        }

        fn user_event(&mut self, event_loop: &ActiveEventLoop, signal: Signal) {
            match signal {
                Signal::Finished(url) => {
                    self.outcome = Ok(Some(url));
                    event_loop.exit();
                }
                Signal::Open(url) if step(&url, &self.request.redirect_uri) == Step::Follow => {
                    if let Some(page) = &self.page {
                        let _ = page.load_url(&url);
                    }
                }
                Signal::Open(_) => {}
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            if matches!(event, WindowEvent::CloseRequested) {
                event_loop.exit();
            }
        }
    }

    fn icon() -> Option<Icon> {
        let image = image::load_from_memory(include_bytes!("../icons/128x128.png"))
            .ok()?
            .into_rgba8();
        let (width, height) = image.dimensions();
        Icon::from_rgba(image.into_raw(), width, height).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REDIRECT: &str = "https://login.microsoftonline.com/common/oauth2/nativeclient";

    #[test]
    fn only_the_final_address_ends_the_login() {
        for url in [
            REDIRECT.to_string(),
            format!("{REDIRECT}?code=abc&state=x"),
            format!("{REDIRECT}#error=x"),
        ] {
            assert_eq!(step(&url, REDIRECT), Step::Finish, "{url}");
        }
        for url in [
            "https://login.live.com/oauth20_authorize.srf",
            "https://login.microsoftonline.com/common/oauth2/nativeclient2?code=abc",
            "https://example.com/?next=https://login.microsoftonline.com/common/oauth2/nativeclient",
            "about:blank",
        ] {
            assert_eq!(step(url, REDIRECT), Step::Follow, "{url}");
        }
    }

    #[test]
    fn pages_that_are_not_encrypted_never_open() {
        for url in [
            "http://login.live.com/",
            "file:///C:/x.html",
            "ms-settings:",
            "javascript:1",
        ] {
            assert_eq!(step(url, REDIRECT), Step::Block, "{url}");
        }
    }
}
