//! System appearance: the macOS accent and focus ring colors handed to the UI, and the
//! native window theme that follows the user's theme setting.

use std::sync::{Mutex, PoisonError};

use sendrook_model::Theme;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

/// Emitted with an [`Appearance`] when the system colors change while the app runs.
pub const CHANGED_EVENT: &str = "appearance://changed";

/// An sRGB color: 8-bit channels and an alpha in `[0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, specta::Type)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f32,
}

/// The system accent color and keyboard focus ring color.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, specta::Type)]
pub struct Appearance {
    pub accent: Rgba,
    pub focus_ring: Rgba,
}

/// The native window theme for a theme setting: `None` follows the system.
pub fn native_theme(theme: &Theme) -> Option<tauri::Theme> {
    match theme {
        Theme::System => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    }
}

/// An [`Rgba`] from sRGB components in `[0, 1]` (clamped); `None` when the color has no
/// sRGB form.
pub fn to_rgba(components: Option<(f64, f64, f64, f64)>) -> Option<Rgba> {
    let (r, g, b, a) = components?;
    let byte = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(Rgba {
        r: byte(r),
        g: byte(g),
        b: byte(b),
        a: a.clamp(0.0, 1.0) as f32,
    })
}

/// The system colors last read, and on macOS the observer that refreshes them.
#[derive(Default)]
pub struct SystemAppearance {
    current: Mutex<Option<Appearance>>,
    #[cfg(target_os = "macos")]
    observer: Mutex<Option<macos::Observer>>,
}

impl SystemAppearance {
    /// `None` outside macOS, or when a system color could not be converted to sRGB.
    pub fn current(&self) -> Option<Appearance> {
        *self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(target_os = "macos")]
    fn set(&self, appearance: Option<Appearance>) {
        if appearance.is_none() {
            eprintln!("appearance: system colors have no sRGB form");
        }
        *self.current.lock().unwrap_or_else(PoisonError::into_inner) = appearance;
    }
}

/// Reads the system colors and starts following their changes, emitting
/// [`CHANGED_EVENT`]. AppKit is only touched on the main thread: elsewhere (and outside
/// macOS) the appearance stays `None`.
pub fn watch<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(target_os = "macos")]
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        let state = app.state::<SystemAppearance>();
        state.set(macos::read(mtm));
        let observer = macos::observe(app.clone(), |app, appearance| {
            app.state::<SystemAppearance>().set(appearance);
            if let Some(appearance) = appearance {
                let _ = tauri::Emitter::emit(app, CHANGED_EVENT, appearance);
            }
        });
        *state
            .observer
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(observer);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Sets the native theme of every open window from the theme setting.
pub fn apply_native_theme<R: Runtime>(app: &AppHandle<R>, theme: &Theme) {
    for window in app.webview_windows().values() {
        if let Err(e) = window.set_theme(native_theme(theme)) {
            eprintln!(
                "appearance: cannot set the theme of {}: {e}",
                window.label()
            );
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2_app_kit::{NSColor, NSColorSpace, NSSystemColorsDidChangeNotification};
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSOperationQueue};
    use tauri::{AppHandle, Runtime};

    use super::{Appearance, Rgba, to_rgba};

    /// Registration of the system colors observer; removed when dropped.
    pub(super) struct Observer(Retained<ProtocolObject<dyn NSObjectProtocol>>);

    // SAFETY: the token is opaque here and only handed back to the default notification
    // center, which is thread-safe.
    unsafe impl Send for Observer {}
    // SAFETY: as above; no method of the token is called.
    unsafe impl Sync for Observer {}

    impl Drop for Observer {
        fn drop(&mut self) {
            // SAFETY: the token was returned by this center's block-based registration.
            unsafe { NSNotificationCenter::defaultCenter().removeObserver(self.0.as_ref()) };
        }
    }

    pub(super) fn read(_mtm: MainThreadMarker) -> Option<Appearance> {
        Some(Appearance {
            accent: srgb(&NSColor::controlAccentColor())?,
            focus_ring: srgb(&NSColor::keyboardFocusIndicatorColor())?,
        })
    }

    fn srgb(color: &NSColor) -> Option<Rgba> {
        let color = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace());
        to_rgba(color.map(|c| {
            (
                c.redComponent(),
                c.greenComponent(),
                c.blueComponent(),
                c.alphaComponent(),
            )
        }))
    }

    /// Calls `changed` with the new colors on the main queue whenever they change.
    pub(super) fn observe<R: Runtime>(
        app: AppHandle<R>,
        changed: fn(&AppHandle<R>, Option<Appearance>),
    ) -> Observer {
        let block = RcBlock::new(move |_: NonNull<NSNotification>| {
            changed(&app, MainThreadMarker::new().and_then(read));
        });
        let queue = NSOperationQueue::mainQueue();
        // SAFETY: the block runs on the main queue and only reads AppKit colors there.
        let token = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSSystemColorsDidChangeNotification),
                None,
                Some(&queue),
                &block,
            )
        };
        Observer(token)
    }
}
