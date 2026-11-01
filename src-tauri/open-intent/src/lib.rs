//! Android delivers "Open With" and "Share" as intents to the activity, which only Kotlin
//! can see. The generated Android project is rebuilt in CI, so the code lives in this plugin.

use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Runtime};

#[derive(serde::Deserialize)]
struct Opened {
    uris: Vec<String>,
}

#[derive(serde::Serialize)]
struct SetHandler {
    handler: Channel<serde_json::Value>,
}

/// `on_open` gets the `content://` URIs of each intent: the one that started the app, then
/// any that arrive while it runs.
pub fn init<R: Runtime>(
    on_open: impl Fn(&AppHandle<R>, Vec<String>) + Send + Sync + 'static,
) -> TauriPlugin<R> {
    Builder::new("open-intent")
        .setup(move |app, api| {
            let plugin =
                api.register_android_plugin("io.github.ziaeemehr.openintent", "OpenIntentPlugin")?;
            let app = app.clone();
            let handler = Channel::new(move |body: InvokeResponseBody| {
                on_open(&app, body.deserialize::<Opened>()?.uris);
                Ok(())
            });
            plugin.run_mobile_plugin::<()>("setHandler", SetHandler { handler })?;
            Ok(())
        })
        .build()
}
