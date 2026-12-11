package dev.local.organizer

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.Context
import android.content.Intent
import android.view.View
import android.widget.RemoteViews
import org.json.JSONObject

/**
 * The home-screen widget.
 *
 * It never opens the database: the core links its own SQLite, and a second
 * copy of the library in the same process would break SQLite's file locking.
 * The app writes what the widget shows into preferences whenever the library
 * changes (see `LaunchPlugin.updateWidget`), and this only draws that.
 */
class NotesWidgetProvider : AppWidgetProvider() {
    companion object {
        private const val PREFERENCES = "xkeeps.widget"
        private const val SNAPSHOT = "snapshot"

        private const val ACTION_OPEN_NOTE = "dev.local.organizer.OPEN_NOTE"
        private const val ACTION_NEW_NOTE = "dev.local.organizer.NEW_NOTE"
        private const val ACTION_TODAY = "dev.local.organizer.TODAY"
        private const val ACTION_DICTATE = "dev.local.organizer.DICTATE"

        private val ROWS = intArrayOf(
            R.id.widget_row_0,
            R.id.widget_row_1,
            R.id.widget_row_2,
            R.id.widget_row_3,
        )
    }

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val views = render(context)
        for (id in ids) {
            manager.updateAppWidget(id, views)
        }
    }

    private fun intent(context: Context, action: String, requestCode: Int, noteId: String? = null): PendingIntent {
        val intent = Intent(context, MainActivity::class.java)
            .setAction(action)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        if (noteId != null) {
            intent.putExtra("note_id", noteId)
            // Distinct data per row, or Android would hand every row the same
            // PendingIntent and they would all open the first note.
            intent.data = android.net.Uri.parse("xkeeps://note/$noteId")
        }
        return PendingIntent.getActivity(
            context,
            requestCode,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private fun render(context: Context): RemoteViews {
        val views = RemoteViews(context.packageName, R.layout.notes_widget)
        val raw = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE).getString(SNAPSHOT, null)
        val snapshot = try {
            JSONObject(raw ?: "{}")
        } catch (_: Exception) {
            JSONObject()
        }

        views.setTextViewText(R.id.widget_title, snapshot.optString("title", context.getString(R.string.app_name)))
        views.setOnClickPendingIntent(R.id.widget_new, intent(context, ACTION_NEW_NOTE, 1))
        views.setOnClickPendingIntent(R.id.widget_today, intent(context, ACTION_TODAY, 2))
        views.setOnClickPendingIntent(R.id.widget_dictate, intent(context, ACTION_DICTATE, 3))
        views.setOnClickPendingIntent(R.id.widget_title, intent(context, Intent.ACTION_MAIN, 4))

        val items = snapshot.optJSONArray("items")
        val count = items?.length() ?: 0
        ROWS.forEachIndexed { index, row ->
            val item = if (index < count) items?.optJSONObject(index) else null
            if (item == null) {
                views.setViewVisibility(row, View.GONE)
                return@forEachIndexed
            }
            val pin = if (item.optBoolean("pinned")) "📌 " else ""
            views.setTextViewText(row, pin + item.optString("title"))
            views.setViewVisibility(row, View.VISIBLE)
            views.setOnClickPendingIntent(row, intent(context, ACTION_OPEN_NOTE, 10 + index, item.optString("id")))
        }

        val empty = if (raw == null) context.getString(R.string.widget_empty) else snapshot.optString("empty", "")
        views.setTextViewText(R.id.widget_empty, empty)
        views.setViewVisibility(R.id.widget_empty, if (count == 0) View.VISIBLE else View.GONE)
        return views
    }
}
