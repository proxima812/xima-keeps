//! Pass-throughs to the platform half.

use serde_json::Value;
use tauri::{AppHandle, Runtime};

use crate::LaunchExt as _;

/// What the app was opened with since the last time this was asked, if
/// anything. Answering clears it.
#[tauri::command]
pub(crate) async fn take_launch<R: Runtime>(app: AppHandle<R>) -> crate::Result<Value> {
    app.launch().take_launch()
}

/// Shows the device's own lock prompt. Answers `{ ok, available }`.
#[tauri::command]
pub(crate) async fn authenticate<R: Runtime>(
    app: AppHandle<R>,
    title: String,
    subtitle: String,
) -> crate::Result<Value> {
    app.launch().authenticate(title, subtitle)
}

/// Replaces what the home-screen widget shows.
#[tauri::command]
pub(crate) async fn update_widget<R: Runtime>(
    app: AppHandle<R>,
    snapshot: Value,
) -> crate::Result<()> {
    app.launch().update_widget(snapshot)
}
