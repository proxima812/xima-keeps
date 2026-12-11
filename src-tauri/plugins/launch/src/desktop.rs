use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tauri::{plugin::PluginApi, AppHandle, Runtime};

/// The desktop half exists so the crate compiles on the development machine.
pub fn init<R: Runtime, C: DeserializeOwned>(
    app: &AppHandle<R>,
    _api: PluginApi<R, C>,
) -> crate::Result<Launch<R>> {
    Ok(Launch(app.clone()))
}

pub struct Launch<R: Runtime>(#[allow(dead_code)] AppHandle<R>);

impl<R: Runtime> Launch<R> {
    /// Off-device nothing can be shared in or tapped on.
    ///
    /// # Errors
    /// Never.
    pub fn take_launch(&self) -> crate::Result<Value> {
        Ok(json!({}))
    }

    /// Off-device there is no lock to ask, and saying so lets the note open.
    ///
    /// # Errors
    /// Never.
    pub fn authenticate(&self, _title: String, _subtitle: String) -> crate::Result<Value> {
        Ok(json!({ "ok": true, "available": false }))
    }

    /// # Errors
    /// Never: there is no home screen to draw on.
    pub fn update_widget(&self, _snapshot: Value) -> crate::Result<()> {
        Ok(())
    }
}
