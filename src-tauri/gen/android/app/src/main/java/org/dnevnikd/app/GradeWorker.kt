package org.dnevnikd.app

// Background new-grade check. Runs the Rust check (same session and token refresh as the app),
// posts a notification for new grades and redraws the widgets, then schedules the next run.
// One-time work chained by itself, because periodic work can't go below 15 minutes.

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.work.Constraints
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import org.dnevnikd.app.widget.BaseWidget
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.TimeUnit

data class AlertSettings(val alerts: Boolean, val intervalMin: Int) {
    companion object {
        fun load(ctx: Context): AlertSettings {
            val base = ctx.dataDir
            val f = listOf(File(base, "settings.json"), File(File(base, ctx.packageName), "settings.json")).firstOrNull { it.exists() }
            val j = try { f?.let { JSONObject(it.readText()) } } catch (e: Exception) { null }
            return AlertSettings(j?.optBoolean("alerts", true) ?: true, (j?.optInt("interval_min", 10) ?: 10).coerceIn(5, 24 * 60))
        }
    }
}

class GradeWorker(ctx: Context, params: WorkerParameters) : Worker(ctx, params) {
    override fun doWork(): Result {
        val ctx = applicationContext
        if (!AlertSettings.load(ctx).alerts) return Result.success()
        try {
            val out = Native.checkGrades(ctx, ctx.dataDir.absolutePath)
            if (out.startsWith("[")) {
                val arr = JSONArray(out)
                if (arr.length() > 0) notify(ctx, arr)
                Log.i(TAG, "check ok, ${arr.length()} new")
            } else {
                Log.w(TAG, "check failed: $out")
            }
            BaseWidget.refreshAll(ctx)
        } catch (e: Throwable) {
            Log.w(TAG, "check crashed", e)
        }
        schedule(ctx, ExistingWorkPolicy.APPEND_OR_REPLACE)
        return Result.success()
    }

    companion object {
        private const val TAG = "dnevnikd"
        private const val WORK = "grade-check"
        private const val CHANNEL = "grades"
        private const val PREFS = "dnevnikd_alerts"

        fun schedule(ctx: Context, policy: ExistingWorkPolicy) {
            val s = AlertSettings.load(ctx)
            val wm = WorkManager.getInstance(ctx)
            if (!s.alerts) {
                wm.cancelUniqueWork(WORK)
                return
            }
            val req = OneTimeWorkRequestBuilder<GradeWorker>()
                .setInitialDelay(s.intervalMin.toLong(), TimeUnit.MINUTES)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
                .build()
            wm.enqueueUniqueWork(WORK, policy, req)
        }

        /** From the activity: restart the chain only when the settings changed. */
        fun sync(ctx: Context) {
            val s = AlertSettings.load(ctx)
            val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            val key = "${s.alerts}/${s.intervalMin}"
            val changed = prefs.getString("scheduled", null) != key
            schedule(ctx, if (changed) ExistingWorkPolicy.REPLACE else ExistingWorkPolicy.KEEP)
            if (changed) prefs.edit().putString("scheduled", key).apply()
        }

        private fun notify(ctx: Context, arr: JSONArray) {
            if (Build.VERSION.SDK_INT >= 33 &&
                ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return
            val nm = ctx.getSystemService(NotificationManager::class.java)
            if (nm.getNotificationChannel(CHANNEL) == null) {
                nm.createNotificationChannel(NotificationChannel(CHANNEL, "Nove ocjene", NotificationManager.IMPORTANCE_DEFAULT))
            }
            val items = (0 until arr.length()).map { arr.getJSONObject(it) }
            val title: String
            val body: String
            if (items.size == 1) {
                title = "Nova ocjena: ${items[0].optString("value")}"
                val date = items[0].optString("date")
                body = if (date.isEmpty()) items[0].optString("course") else "${items[0].optString("course")} · $date"
            } else {
                title = "${items.size} nove ocjene"
                body = items.joinToString(", ") { "${it.optString("value")} ${it.optString("course")}" }
            }
            val open = Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            val pi = PendingIntent.getActivity(ctx, 1, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val n = NotificationCompat.Builder(ctx, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_d)
                .setColor(0xFFFF6B1A.toInt())
                .setContentTitle(title)
                .setContentText(body)
                .setStyle(NotificationCompat.BigTextStyle().bigText(body))
                .setContentIntent(pi)
                .setAutoCancel(true)
                .build()
            NotificationManagerCompat.from(ctx).notify((System.currentTimeMillis() % Int.MAX_VALUE).toInt(), n)
        }
    }
}
