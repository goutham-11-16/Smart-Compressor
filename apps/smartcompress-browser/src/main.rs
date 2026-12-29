//! Pure-Rust isolated embedded Google Photos browser window (`wry` + `tao`).
//!
//! Matches the BitChord in-app browser session pattern:
//! - Uses a **dedicated isolated WebView profile** (`WebContext`) inside SmartCompress's
//!   own app-data folder so your login persists across restarts WITHOUT sharing cookies
//!   with Chrome/Firefox/Edge.
//! - Next time you tap **Google Photos**, you're already logged in and land directly on
//!   your library.
//! - Run `smartcompress-browser clear` (or click **Clear Session** in SmartCompress) to
//!   wipe the isolated profile directory cleanly.
//! - When you open any video on `photos.google.com`, an automatic **floating Fluent Glass
//!   popup** appears right inside the window asking **"Compress this video?"** with
//!   selectable quality tiers (`Maximum Quality`, `Balanced`, `Maximum Savings`).
//!
//! Privacy guarantee:
//! - Loads `accounts.google.com` and `photos.google.com` directly inside the OS WebView.
//! - SmartCompress never reads, logs, stores, or transmits passwords.

use google_photos::{GOOGLE_PHOTOS_HOME_URL, GOOGLE_PHOTOS_LOGIN_URL};
use std::path::PathBuf;
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::{WebContext, WebViewBuilder};

/// Lightweight floating Fluent Glass popup injected on `photos.google.com`.
/// Detects when the user opens a photo/video view (`/photo/` or `<video>` element)
/// and sends the user's explicit choice back to Rust via `window.ipc.postMessage`.
const POPUP_INIT_SCRIPT: &str = r#"
(() => {
  if (!location.hostname.endsWith('photos.google.com')) return;

  const POPUP_ID = 'sc-floating-popup';
  let lastUrl = '';
  let dismissedFor = '';
  let selectedTier = 'balanced';

  function createPopup(videoUrl, hasVideo) {
    if (dismissedFor === videoUrl) return;
    let el = document.getElementById(POPUP_ID);
    if (el) {
      el.dataset.url = videoUrl;
      return;
    }

    el = document.createElement('div');
    el.id = POPUP_ID;
    el.dataset.url = videoUrl;
    el.style.cssText = [
      'position:fixed',
      'right:22px',
      'bottom:22px',
      'width:330px',
      'z-index:2147483647',
      'background:rgba(24,26,30,0.88)',
      'backdrop-filter:blur(18px)',
      '-webkit-backdrop-filter:blur(18px)',
      'border:1px solid rgba(96,205,255,0.45)',
      'box-shadow:0 16px 40px rgba(0,0,0,0.55), inset 0 1px 0 rgba(255,255,255,0.18)',
      'border-radius:14px',
      'padding:16px',
      'color:#f0f0f2',
      'font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif',
      'font-size:13px',
      'line-height:1.4',
    ].join(';');

    const title = hasVideo ? 'Compress this video?' : 'SmartCompress Assistant';
    const sub = hasVideo
      ? 'Video detected — choose quality before starting. Original is NEVER deleted.'
      : 'Open a video to compress while preserving date, GPS & HDR.';

    el.innerHTML = `
      <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:8px;">
        <div style="display:flex;align-items:center;gap:8px;">
          <span style="display:inline-flex;width:24px;height:24px;border-radius:7px;background:#60CDFF;color:#0c0e12;font-weight:700;font-size:11px;align-items:center;justify-content:center;">SC</span>
          <strong style="font-size:14px;">${title}</strong>
        </div>
        <button id="sc-close" style="background:none;border:none;color:#9aa0a6;font-size:18px;cursor:pointer;padding:0 4px;">×</button>
      </div>
      <div style="color:#b8bcc4;font-size:12px;margin-bottom:10px;">${sub}</div>
      <div style="display:flex;flex-direction:column;gap:6px;margin-bottom:12px;">
        <label style="display:flex;justify-content:space-between;align-items:center;padding:6px 8px;border-radius:8px;background:rgba(255,255,255,0.06);cursor:pointer;">
          <span><input type="radio" name="sc-tier" value="max_quality" style="accent-color:#60CDFF;margin-right:6px;">Maximum Quality</span>
          <span style="color:#6ccb5f;font-size:11px;">~32% smaller</span>
        </label>
        <label style="display:flex;justify-content:space-between;align-items:center;padding:6px 8px;border-radius:8px;background:rgba(96,205,255,0.14);border:1px solid rgba(96,205,255,0.35);cursor:pointer;">
          <span><input type="radio" name="sc-tier" value="balanced" checked style="accent-color:#60CDFF;margin-right:6px;">Balanced (Rec.)</span>
          <span style="color:#6ccb5f;font-size:11px;">~50% smaller</span>
        </label>
        <label style="display:flex;justify-content:space-between;align-items:center;padding:6px 8px;border-radius:8px;background:rgba(255,255,255,0.06);cursor:pointer;">
          <span><input type="radio" name="sc-tier" value="max_savings" style="accent-color:#60CDFF;margin-right:6px;">Maximum Savings</span>
          <span style="color:#6ccb5f;font-size:11px;">~66% smaller</span>
        </label>
      </div>
      <div style="display:flex;gap:8px;">
        <button id="sc-approve" style="flex:1;background:#60CDFF;color:#0c0e12;border:none;border-radius:8px;padding:8px 10px;font-weight:700;cursor:pointer;">Approve &amp; Queue</button>
        <button id="sc-dismiss" style="background:rgba(255,255,255,0.08);color:#f0f0f2;border:1px solid rgba(255,255,255,0.14);border-radius:8px;padding:8px 10px;cursor:pointer;">Skip</button>
      </div>
      <div id="sc-status" style="margin-top:8px;font-size:11px;color:#6ccb5f;display:none;"></div>
    `;

    document.body.appendChild(el);

    el.querySelectorAll('input[name="sc-tier"]').forEach(r => {
      r.addEventListener('change', (e) => { selectedTier = e.target.value; });
    });

    const dismiss = () => {
      dismissedFor = videoUrl;
      el.remove();
    };
    el.querySelector('#sc-close').onclick = dismiss;
    el.querySelector('#sc-dismiss').onclick = dismiss;
    el.querySelector('#sc-approve').onclick = () => {
      const payload = JSON.stringify({
        action: 'queue_video',
        url: location.href,
        profile: selectedTier,
      });
      if (window.ipc && window.ipc.postMessage) {
        window.ipc.postMessage(payload);
      }
      const st = el.querySelector('#sc-status');
      st.style.display = 'block';
      st.textContent = 'Sent to SmartCompress! Download/export the video to run local compression safely.';
    };
  }

  function checkView() {
    const href = location.href;
    const isMediaRoute = href.includes('/photo/') || href.includes('/video/');
    const hasVideo = !!document.querySelector('video');
    if (isMediaRoute || hasVideo) {
      if (href !== lastUrl || !document.getElementById(POPUP_ID)) {
        lastUrl = href;
        createPopup(href, hasVideo);
      }
    } else {
      lastUrl = href;
      const el = document.getElementById(POPUP_ID);
      if (el) el.remove();
    }
  }

  setInterval(checkView, 1200);
})();
"#;

fn isolated_profile_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support"))
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));

    base.join("SmartCompress").join("browser-profile")
}

fn queue_file_path() -> PathBuf {
    isolated_profile_dir()
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("queued_item.json")
}

fn main() -> wry::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let profile_dir = isolated_profile_dir();

    if args.get(1).map(String::as_str) == Some("clear") {
        if profile_dir.exists() {
            let _ = std::fs::remove_dir_all(&profile_dir);
        }
        let q = queue_file_path();
        if q.exists() {
            let _ = std::fs::remove_file(&q);
        }
        return Ok(());
    }

    let _ = std::fs::create_dir_all(&profile_dir);

    let target_url = match args.get(1).map(String::as_str) {
        Some("library") | Some("home") => GOOGLE_PHOTOS_HOME_URL.to_string(),
        Some("login") | Some("signin") | None => {
            // If the isolated profile already has session files, open Google Photos directly
            // (user stays logged in, just like BitChord!).
            let has_session = profile_dir.join("cookies.sqlite").exists()
                || profile_dir.join("Default").exists()
                || std::fs::read_dir(&profile_dir)
                    .map(|mut d| d.next().is_some())
                    .unwrap_or(false);
            if has_session {
                GOOGLE_PHOTOS_HOME_URL.to_string()
            } else {
                GOOGLE_PHOTOS_LOGIN_URL.to_string()
            }
        }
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
        .with_title("SmartCompress — Google Photos (Isolated Session)")
        .with_inner_size(tao::dpi::LogicalSize::new(1140.0, 780.0))
        .with_min_inner_size(tao::dpi::LogicalSize::new(720.0, 520.0))
        .build(&event_loop)
        .expect("failed to create SmartCompress Google Photos window");

    let mut web_context = WebContext::new(Some(profile_dir));
    let queue_path = queue_file_path();

    let _webview = WebViewBuilder::with_web_context(&mut web_context)
        .with_url(&target_url)
        .with_initialization_script(POPUP_INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let body = req.body().as_str();
            if body.contains("\"queue_video\"") {
                if let Some(parent) = queue_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&queue_path, body);
            }
        })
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
