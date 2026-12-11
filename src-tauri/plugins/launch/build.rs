// Called from the WebView, like dictation: what was shared into the app is
// handed straight to the screen that turns it into a note, and the fingerprint
// prompt answers the screen that asked for it. The core never needs to hold
// either on the way through.
const COMMANDS: &[&str] = &["take_launch", "authenticate", "update_widget"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS)
        .android_path("android")
        .build();
}
