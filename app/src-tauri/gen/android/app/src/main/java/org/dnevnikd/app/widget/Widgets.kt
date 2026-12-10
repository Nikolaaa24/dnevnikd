package org.dnevnikd.app.widget

// Home-screen widgets. They only read <app data dir>/widget.json, which the app (Rust,
// src-tauri/src/widget.rs) rewrites after every successful sync. No network, no tokens here.

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.style.ForegroundColorSpan
import android.text.style.RelativeSizeSpan
import android.text.style.StrikethroughSpan
import android.text.style.StyleSpan
import android.widget.RemoteViews
import org.dnevnikd.app.MainActivity
import org.dnevnikd.app.R
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

private val EMBER = Color.parseColor("#FF6B1A")
private val TEXT = Color.parseColor("#E8E8E6")
private val MUTED = Color.parseColor("#868A91")
private val FAINT = Color.parseColor("#5A5E65")
private val OK = Color.parseColor("#3ECF8E")
private val WARN = Color.parseColor("#F2B33D")
private val DANGER = Color.parseColor("#E5484D")

private val DAYS = arrayOf("Ned", "Pon", "Uto", "Sri", "Čet", "Pet", "Sub")

private fun gradeColor(v: String) = when (v) {
    "5" -> OK
    "4" -> Color.parseColor("#8FD16A")
    "3" -> WARN
    "2" -> Color.parseColor("#FF8A3A")
    "1" -> DANGER
    else -> MUTED
}

private fun SpannableStringBuilder.add(text: String, color: Int? = null, bold: Boolean = false, strike: Boolean = false, size: Float? = null): SpannableStringBuilder {
    val start = length
    append(text)
    if (color != null) setSpan(ForegroundColorSpan(color), start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    if (bold) setSpan(StyleSpan(Typeface.BOLD), start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    if (strike) setSpan(StrikethroughSpan(), start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    if (size != null) setSpan(RelativeSizeSpan(size), start, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    return this
}

private fun today(): String = SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date())
private fun nowHm(): String = SimpleDateFormat("HH:mm", Locale.US).format(Date())

private fun JSONArray.objects(): List<JSONObject> = (0 until length()).map { getJSONObject(it) }

abstract class BaseWidget : AppWidgetProvider() {
    abstract val title: String
    abstract fun fill(ctx: Context, d: JSONObject, v: RemoteViews)

    override fun onUpdate(ctx: Context, mgr: AppWidgetManager, ids: IntArray) {
        ids.forEach { render(ctx, mgr, it) }
    }

    private fun render(ctx: Context, mgr: AppWidgetManager, id: Int) {
        val v = RemoteViews(ctx.packageName, R.layout.widget)
        v.setTextViewText(R.id.w_title, title.uppercase())
        val d = load(ctx)
        if (d == null || d.optLong("updated") == 0L) {
            v.setTextViewText(R.id.w_big, "<d_>")
            v.setTextViewText(R.id.w_body, "Otvori dnevnikd da se podaci učitaju.")
            v.setTextViewText(R.id.w_updated, "")
        } else {
            v.setTextViewText(R.id.w_updated, SimpleDateFormat("HH:mm", Locale.US).format(Date(d.optLong("updated") * 1000)))
            v.setTextViewText(R.id.w_big, "")
            v.setTextViewText(R.id.w_body, "")
            fill(ctx, d, v)
        }
        val open = Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val pi = PendingIntent.getActivity(ctx, 0, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        v.setOnClickPendingIntent(R.id.w_root, pi)
        mgr.updateAppWidget(id, v)
    }

    companion object {
        private val ALL = listOf(TodayWidget::class.java, NextWidget::class.java, SuccessWidget::class.java, GradesWidget::class.java, AbsencesWidget::class.java)

        fun load(ctx: Context): JSONObject? {
            val base = ctx.dataDir
            val f = listOf(File(base, "widget.json"), File(File(base, ctx.packageName), "widget.json")).firstOrNull { it.exists() } ?: return null
            return try { JSONObject(f.readText()) } catch (e: Exception) { null }
        }

        /** Redraw every placed widget (called when the app goes to background). */
        fun refreshAll(ctx: Context) {
            val mgr = AppWidgetManager.getInstance(ctx)
            for (cls in ALL) {
                val ids = mgr.getAppWidgetIds(ComponentName(ctx, cls))
                if (ids.isEmpty()) continue
                ctx.sendBroadcast(Intent(ctx, cls).setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE).putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids))
            }
        }

        fun dayLessons(d: JSONObject, date: String): List<JSONObject> =
            d.optJSONArray("days")?.objects()?.firstOrNull { it.optString("date") == date }?.optJSONArray("lessons")?.objects() ?: emptyList()
    }
}

class TodayWidget : BaseWidget() {
    override val title: String
        get() {
            val c = Calendar.getInstance()
            return "Danas · ${DAYS[c.get(Calendar.DAY_OF_WEEK) - 1]} ${c.get(Calendar.DAY_OF_MONTH)}.${c.get(Calendar.MONTH) + 1}."
        }

    override fun fill(ctx: Context, d: JSONObject, v: RemoteViews) {
        val lessons = dayLessons(d, today())
        if (lessons.isEmpty()) {
            v.setTextViewText(R.id.w_big, "Slobodno")
            v.setTextViewText(R.id.w_body, SpannableStringBuilder().add("Nema časova danas.", MUTED))
            return
        }
        val now = nowHm()
        val sb = SpannableStringBuilder()
        for (l in lessons) {
            val cancelled = l.optBoolean("cancelled")
            val current = l.optString("start") <= now && now < l.optString("end")
            val past = l.optString("end") <= now
            if (sb.isNotEmpty()) sb.append("\n")
            sb.add(if (current) "▸" else " ", EMBER)
            sb.add("${l.optInt("order")} ", FAINT)
            sb.add("${l.optString("start")} ", if (current) EMBER else FAINT)
            sb.add(l.optString("course"), if (past) FAINT else TEXT, bold = current, strike = cancelled)
        }
        v.setTextViewText(R.id.w_body, sb)
    }
}

class NextWidget : BaseWidget() {
    override val title = "Sljedeći čas"

    override fun fill(ctx: Context, d: JSONObject, v: RemoteViews) {
        val now = nowHm()
        val t = today()
        val active = { l: JSONObject -> !l.optBoolean("cancelled") }
        val todays = dayLessons(d, t).filter(active)
        todays.firstOrNull { it.optString("start") <= now && now < it.optString("end") }?.let { cur ->
            val after = todays.firstOrNull { it.optString("start") >= cur.optString("end") }
            v.setTextViewText(R.id.w_big, cur.optString("course"))
            val sb = SpannableStringBuilder().add("SADA ", EMBER, bold = true).add("do ${cur.optString("end")}", MUTED)
            if (after != null) sb.append("\n").add("zatim ", FAINT).add("${after.optString("start")} ${after.optString("course")}", TEXT)
            v.setTextViewText(R.id.w_body, sb)
            return
        }
        todays.firstOrNull { it.optString("start") > now }?.let { nx ->
            v.setTextViewText(R.id.w_big, nx.optString("course"))
            v.setTextViewText(R.id.w_body, SpannableStringBuilder().add("u ${nx.optString("start")}", EMBER, bold = true).add("  ${nx.optString("teacher")}", MUTED))
            return
        }
        // later this week
        val later = d.optJSONArray("days")?.objects()?.filter { it.optString("date") > t }
            ?.firstNotNullOfOrNull { day -> day.optJSONArray("lessons")?.objects()?.firstOrNull(active)?.let { day to it } }
        if (later != null) {
            val (day, l) = later
            val ds = day.optString("date")
            val c = Calendar.getInstance().apply { time = SimpleDateFormat("yyyy-MM-dd", Locale.US).parse(ds)!! }
            v.setTextViewText(R.id.w_big, l.optString("course"))
            v.setTextViewText(R.id.w_body, SpannableStringBuilder().add("${DAYS[c.get(Calendar.DAY_OF_WEEK) - 1]} ${l.optString("start")}", EMBER, bold = true).add("  ${l.optString("teacher")}", MUTED))
        } else {
            v.setTextViewText(R.id.w_big, "Kraj sedmice")
            v.setTextViewText(R.id.w_body, SpannableStringBuilder().add("Nema više časova ove sedmice.", MUTED))
        }
    }
}

class SuccessWidget : BaseWidget() {
    override val title = "Opšti uspjeh"

    override fun fill(ctx: Context, d: JSONObject, v: RemoteViews) {
        val s = d.optString("success", "—")
        val color = when (s.toDoubleOrNull() ?: 0.0) {
            in 4.5..5.0 -> OK
            in 3.5..4.5 -> Color.parseColor("#8FD16A")
            in 2.5..3.5 -> WARN
            else -> DANGER
        }
        v.setTextViewText(R.id.w_big, SpannableStringBuilder().add(s, color, bold = true, size = 1.5f))
        v.setTextViewText(R.id.w_body, SpannableStringBuilder()
            .add(d.optString("success_label"), TEXT, bold = true).append("\n")
            .add("${d.optInt("graded_subjects")} predmeta", FAINT))
    }
}

class GradesWidget : BaseWidget() {
    override val title = "Nove ocjene"

    override fun fill(ctx: Context, d: JSONObject, v: RemoteViews) {
        val grades = d.optJSONArray("grades")?.objects() ?: emptyList()
        if (grades.isEmpty()) {
            v.setTextViewText(R.id.w_body, SpannableStringBuilder().add("Nema novih ocjena.", MUTED))
            return
        }
        val sb = SpannableStringBuilder()
        for (g in grades) {
            if (sb.isNotEmpty()) sb.append("\n")
            val value = g.optString("value")
            sb.add(" ${value.padEnd(2)}", gradeColor(value), bold = true)
            sb.add(" ${g.optString("date").padEnd(7)}", FAINT)
            sb.add(g.optString("course"), TEXT)
        }
        v.setTextViewText(R.id.w_body, sb)
    }
}

class AbsencesWidget : BaseWidget() {
    override val title = "Izostanci"

    override fun fill(ctx: Context, d: JSONObject, v: RemoteViews) {
        val un = d.optInt("unjustified")
        v.setTextViewText(R.id.w_big, SpannableStringBuilder()
            .add("${d.optInt("justified")}", OK, bold = true).add(" / ", FAINT)
            .add("$un", if (un > 0) DANGER else MUTED, bold = true).add(" / ", FAINT)
            .add("${d.optInt("pending")}", WARN, bold = true))
        v.setTextViewText(R.id.w_body, SpannableStringBuilder()
            .add("opravdani", OK).add(" · ", FAINT).add("neopravdani", if (un > 0) DANGER else MUTED).add(" · ", FAINT).add("neriješeni", WARN))
    }
}
