//! Pure-Rust embedded Google Photos browser window (`wry` + `tao`).
//!
//! Uses the OS native WebView engine:
//! - Linux: WebKitGTK (`webkit2gtk-4.1`)
//! - Windows: WebView2 (Edge Chromium)
//! - macOS: WKWebView
//!
//! Privacy guarantee:
//! - Loads `accounts.google.com` and `photos.google.com` directly inside the WebView.
//! - SmartCompress never reads, logs, stores, or transmits passwords or session cookies.
//! - Zero Node.js, Electron, or external browser dependency required.

use google_photos::{GOOGLE_PHOTOS_HOME_URL, GOOGLE_PHOTOS_LOGIN_URL};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::WebViewBuilder;

fn main() -> wry::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let target_url = match args.get(1).map(String::as_str) {
        Some("library") | Some("home") => GOOGLE_PHOTOS_HOME_URL.to_string(),
        Some("login") | Some("signin") | None => GOOGLE_PHOTOS_LOGIN_URL.to_string(),
        Some(custom)
            if custom.starts_with("https://accounts.google.com/")
                || custom.starts_with("https://photos.google.com/") =>
        {
            custom.to_string()
        }
        Some(_) => GOOGLE_PHOTOS_LOGIN_URL.to_string(),
    };

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("SmartCompress — Google Photos")
        .with_inner_size(tao::dpi::LogicalSize::new(1120.0, 760.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(720.0, 520.0))
        .build(&event_loop)
        .expect("failed to create SmartCompress Google Photos window");

    // Allow only Google authentication & Google Photos origins inside the embedded view
    let _webview = WebViewBuilder::new()
        .with_url(&target_url)
        .with_navigation_handler(|url| {
            url.starts_with("https://accounts.google.com")
                || url.starts_with("https://photos.google.com")
                || url.starts_with("https://myaccount.google.com")
                || url.starts_with("https://lh3.googleusercontent.com")
                || url.starts_with("https://content.googleapis.com")
                || url.starts_with("https://photos.fife.usercontent.google.com")
                || url.starts_with("https://www.google.com")
                || url.starts_with("about:blank")
        })
        .build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
