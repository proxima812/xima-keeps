//! What the app was opened with, and two things only Android can do for it.
//!
//! * A text, a link or files shared from another app, a tap on the home-screen
//!   widget or on the quick-settings tile all arrive as an intent on the
//!   activity — often before any JavaScript exists. The Kotlin half holds the
//!   request until the WebView asks for it, exactly as dictation does.
//! * The device's own lock — fingerprint, face or screen PIN — guards a locked
//!   note.
//! * The widget on the home screen draws what the app last told it.
//!
//! Payloads pass through as JSON: the shapes are the screen's business, and
//! this crate would only be restating them.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Manager, Runtime,
};

mod commands;
#[cfg(desktop)]
mod desktop;
mod error;
#[cfg(mobile)]
mod mobile;

pub use error::{Error, Result};

#[cfg(desktop)]
use desktop::Launch;
#[cfg(mobile)]
use mobile::Launch;

pub trait LaunchExt<R: Runtime> {
    fn launch(&self) -> &Launch<R>;
}

impl<R: Runtime, T: Manager<R>> crate::LaunchExt<R> for T {
    fn launch(&self) -> &Launch<R> {
        self.state::<Launch<R>>().inner()
    }
}

/// Initialises the plugin.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("launch")
        .invoke_handler(tauri::generate_handler![
            commands::take_launch,
            commands::authenticate,
            commands::update_widget,
        ])
        .setup(|app, api| {
            #[cfg(mobile)]
            let launch = mobile::init(app, api)?;
            #[cfg(desktop)]
            let launch = desktop::init(app, api)?;
            app.manage(launch);
            Ok(())
        })
        .build()
}
