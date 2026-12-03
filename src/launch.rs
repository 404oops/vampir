//! Starting the application.

use gpui::{App, Application};

/// Runs `application`, calling `on_launch` once it has finished launching —
/// where a host would otherwise pass its closure to [`Application::run`].
///
/// ```no_run
/// # fn application() -> gpui::Application { unimplemented!() }
/// fn main() {
///     vampir::run(application(), |cx| {
///         vampir::bind_keys(cx);
///         // the host's own bindings and menus, then `cx.open_window(..)`
///     });
/// }
/// ```
///
/// On macOS, gpui-ce 0.3.0 as published calls the launch closure while it
/// still holds its platform lock, and opening a window or setting the menus
/// takes that lock again: an app that does either straight from
/// `Application::run` hangs before its first window. This runs `on_launch`
/// on the next turn of the main thread instead, once the platform has let go,
/// and is a plain `run` everywhere else.
pub fn run(application: Application, on_launch: impl FnOnce(&mut App) + 'static) {
    application.run(move |cx| {
        if cfg!(target_os = "macos") {
            cx.spawn(async move |cx| cx.update(on_launch)).detach();
        } else {
            on_launch(cx);
        }
    });
}
