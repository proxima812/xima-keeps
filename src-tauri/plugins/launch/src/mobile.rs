use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use tauri::{
    plugin::{PluginApi, PluginHandle},
    AppHandle, Runtime,
};

/// Binds the Kotlin class registered under this identifier.
pub fn init<R: Runtime, C: DeserializeOwned>(
    _app: &AppHandle<R>,
    api: PluginApi<R, C>,
) -> crate::Result<Launch<R>> {
    let handle = api.register_android_plugin("dev.local.organizer.launch", "LaunchPlugin")?;
    Ok(Launch(handle))
}

pub struct Launch<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> Launch<R> {
    /// # Errors
    /// Fails when the Kotlin side cannot be reached.
    pub fn take_launch(&self) -> crate::Result<Value> {
        self.0
            .run_mobile_plugin("takeLaunch", ())
            .map_err(Into::into)
    }

    /// # Errors
    /// Fails when the Kotlin side cannot be reached.
    pub fn authenticate(&self, title: String, subtitle: String) -> crate::Result<Value> {
        self.0
            .run_mobile_plugin("authenticate", json!({ "title": title, "subtitle": subtitle }))
            .map_err(Into::into)
    }

    /// # Errors
    /// Fails when the Kotlin side cannot be reached.
    pub fn update_widget(&self, snapshot: Value) -> crate::Result<()> {
        self.0
            .run_mobile_plugin::<Value>("updateWidget", json!({ "snapshot": snapshot.to_string() }))
            .map(|_| ())
            .map_err(Into::into)
    }
}
