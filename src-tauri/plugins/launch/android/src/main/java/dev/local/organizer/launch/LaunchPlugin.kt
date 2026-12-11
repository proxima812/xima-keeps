package dev.local.organizer.launch

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import android.util.Base64
import android.webkit.WebView
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
internal class AuthenticateArgs {
    var title: String = ""
    var subtitle: String = ""
}

@InvokeArg
internal class WidgetArgs {
    /** JSON the widget provider reads back; see `NotesWidgetProvider`. */
    var snapshot: String = "{}"
}

/**
 * What the app was opened with, the device lock, and the widget.
 *
 * Every way into the app from outside it — «Поделиться» in another app, a row
 * or a button on the home-screen widget, the quick-settings tile — is an intent
 * on the activity. It can arrive before the WebView exists, so it is held here
 * until the screen asks, and consumed by the asking.
 */
@TauriPlugin
class LaunchPlugin(private val activity: Activity) : Plugin(activity) {
    companion object {
        const val ACTION_OPEN_NOTE = "dev.local.organizer.OPEN_NOTE"
        const val ACTION_NEW_NOTE = "dev.local.organizer.NEW_NOTE"
        const val ACTION_TODAY = "dev.local.organizer.TODAY"
        const val EXTRA_NOTE_ID = "note_id"

        /** Shared with `NotesWidgetProvider`, which reads what is written here. */
        const val WIDGET_PREFERENCES = "xkeeps.widget"
        const val WIDGET_SNAPSHOT = "snapshot"
        const val WIDGET_PROVIDER = "dev.local.organizer.NotesWidgetProvider"

        /** Mirrors the core's attachment limit, so nothing is read only to be refused. */
        private const val MAX_FILE_BYTES = 25L * 1024 * 1024
        private const val MAX_FILES = 10

        private const val AUTHENTICATORS =
            BiometricManager.Authenticators.BIOMETRIC_WEAK or
                BiometricManager.Authenticators.DEVICE_CREDENTIAL
    }

    /** One pending request, or null. Replaced by a newer one. */
    private var pending: Intent? = null

    override fun load(webView: WebView) {
        capture(activity.intent)
    }

    override fun onNewIntent(intent: Intent) {
        capture(intent)
    }

    private fun capture(intent: Intent?) {
        val action = intent?.action ?: return
        val ours = action == Intent.ACTION_SEND ||
            action == Intent.ACTION_SEND_MULTIPLE ||
            action == ACTION_OPEN_NOTE ||
            action == ACTION_NEW_NOTE ||
            action == ACTION_TODAY
        if (!ours) {
            return
        }
        // A copy, because the original is about to be neutralised: the activity
        // keeps the intent that started it, and every return from the
        // background would otherwise deliver the same share again.
        pending = Intent(intent)
        intent.action = Intent.ACTION_MAIN
    }

    @Command
    fun takeLaunch(invoke: Invoke) {
        val intent = pending
        pending = null
        val result = JSObject()
        if (intent == null) {
            invoke.resolve(result)
            return
        }
        when (intent.action) {
            ACTION_OPEN_NOTE -> {
                result.put("kind", "open_note")
                result.put("noteId", intent.getStringExtra(EXTRA_NOTE_ID) ?: "")
            }
            ACTION_NEW_NOTE -> result.put("kind", "new_note")
            ACTION_TODAY -> result.put("kind", "today")
            else -> {
                result.put("kind", "share")
                result.put("share", readShare(intent))
            }
        }
        invoke.resolve(result)
    }

    private fun readShare(intent: Intent): JSObject {
        val share = JSObject()
        share.put("text", intent.getStringExtra(Intent.EXTRA_TEXT) ?: "")
        share.put("subject", intent.getStringExtra(Intent.EXTRA_SUBJECT) ?: "")

        val uris = mutableListOf<Uri>()
        if (intent.action == Intent.ACTION_SEND_MULTIPLE) {
            streamList(intent)?.let { uris.addAll(it) }
        } else {
            stream(intent)?.let { uris.add(it) }
        }

        val files = JSArray()
        for (uri in uris.take(MAX_FILES)) {
            readFile(uri)?.let { files.put(it) }
        }
        share.put("files", files)
        return share
    }

    @Suppress("DEPRECATION")
    private fun stream(intent: Intent): Uri? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        } else {
            intent.getParcelableExtra(Intent.EXTRA_STREAM)
        }

    @Suppress("DEPRECATION")
    private fun streamList(intent: Intent): List<Uri>? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
        } else {
            intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
        }

    /** One shared file as name, type and base64, or null when it cannot be read. */
    private fun readFile(uri: Uri): JSObject? {
        val resolver = activity.contentResolver
        var name = "file"
        var size = -1L
        try {
            resolver.query(uri, null, null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val nameIndex = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (nameIndex >= 0) cursor.getString(nameIndex)?.let { name = it }
                    val sizeIndex = cursor.getColumnIndex(OpenableColumns.SIZE)
                    if (sizeIndex >= 0 && !cursor.isNull(sizeIndex)) size = cursor.getLong(sizeIndex)
                }
            }
        } catch (_: Exception) {
            // Some providers refuse the query and still serve the bytes.
        }
        if (size > MAX_FILE_BYTES) {
            return null
        }
        val bytes = try {
            resolver.openInputStream(uri)?.use { it.readBytes() }
        } catch (_: Exception) {
            null
        } ?: return null
        if (bytes.size > MAX_FILE_BYTES) {
            return null
        }
        val file = JSObject()
        file.put("name", name)
        file.put("mime", resolver.getType(uri) ?: "application/octet-stream")
        file.put("data", Base64.encodeToString(bytes, Base64.NO_WRAP))
        return file
    }

    /**
     * The device's own lock: fingerprint, face, or the screen PIN behind them.
     *
     * A phone with no lock at all has nothing to ask, and says so with
     * `available: false` — the note opens, and the screen can explain why the
     * lock did not stop it.
     */
    @Command
    fun authenticate(invoke: Invoke) {
        val args = invoke.parseArgs(AuthenticateArgs::class.java)
        val host = activity as? FragmentActivity
        val result = JSObject()

        val manager = BiometricManager.from(activity)
        if (host == null || manager.canAuthenticate(AUTHENTICATORS) != BiometricManager.BIOMETRIC_SUCCESS) {
            result.put("ok", true)
            result.put("available", false)
            invoke.resolve(result)
            return
        }

        activity.runOnUiThread {
            val prompt = BiometricPrompt(
                host,
                ContextCompat.getMainExecutor(activity),
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(outcome: BiometricPrompt.AuthenticationResult) {
                        result.put("ok", true)
                        result.put("available", true)
                        invoke.resolve(result)
                    }

                    override fun onAuthenticationError(code: Int, message: CharSequence) {
                        result.put("ok", false)
                        result.put("available", true)
                        invoke.resolve(result)
                    }
                    // A finger that did not match is not an answer yet: the
                    // sheet stays up and says so itself.
                },
            )
            val info = BiometricPrompt.PromptInfo.Builder()
                .setTitle(args.title)
                .setSubtitle(args.subtitle.ifEmpty { null })
                .setAllowedAuthenticators(AUTHENTICATORS)
                .build()
            prompt.authenticate(info)
        }
    }

    /** Stores what the widget shows and asks every placed widget to redraw. */
    @Command
    fun updateWidget(invoke: Invoke) {
        val args = invoke.parseArgs(WidgetArgs::class.java)
        activity
            .getSharedPreferences(WIDGET_PREFERENCES, Context.MODE_PRIVATE)
            .edit()
            .putString(WIDGET_SNAPSHOT, args.snapshot)
            .apply()

        val component = ComponentName(activity.packageName, WIDGET_PROVIDER)
        val ids = AppWidgetManager.getInstance(activity).getAppWidgetIds(component)
        if (ids.isNotEmpty()) {
            val update = Intent(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
            update.component = component
            update.putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids)
            activity.sendBroadcast(update)
        }
        invoke.resolve()
    }
}
