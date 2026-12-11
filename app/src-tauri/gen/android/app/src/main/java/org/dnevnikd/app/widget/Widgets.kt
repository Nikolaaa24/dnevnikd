package org.dnevnikd.app.widget

// Home-screen widgets. They only read <app data dir>/widget.json, which the app (Rust,
// src-tauri/src/widget.rs) rewrites after every successful sync. No network, no tokens here.

import android.app.AlarmManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.view.View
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
    /** Simple widgets fill the shared layout (title / big / body); richer ones override [render]. */
    open val title: String = ""
    open fun fill(ctx: Context, d: JSONObject, v: RemoteViews) {}

    override fun onUpdate(ctx: Context, mgr: AppWidgetManager, ids: IntArray) {
        ids.forEach { render(ctx, mgr, it) }
    }

    override fun onAppWidgetOptionsChanged(ctx: Context, mgr: AppWidgetManager, id: Int, opts: Bundle) {
        render(ctx, mgr, id)
    }

    protected open fun render(ctx: Context, mgr: AppWidgetManager, id: Int) {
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
        v.setOnClickPendingIntent(R.id.w_root, openApp(ctx))
        mgr.updateAppWidget(id, v)
    }

    protected fun openApp(ctx: Context): PendingIntent {
        val open = Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        return PendingIntent.getActivity(ctx, 0, open, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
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

private val EMBER2 = Color.parseColor("#FF8A3A")
private val ON_EMBER = Color.parseColor("#140A03")

/** "Danas": one dzn-item row per lesson, current one lit in ember, day progress under the header. */
class TodayWidget : BaseWidget() {
    private enum class St { PAST, NOW, NEXT, LATER, CANCELLED }

    override fun onUpdate(ctx: Context, mgr: AppWidgetManager, ids: IntArray) {
        super.onUpdate(ctx, mgr, ids)
        scheduleTick(ctx)
    }

    override fun onDisabled(ctx: Context) {
        (ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager).cancel(tickIntent(ctx))
    }

    override fun render(ctx: Context, mgr: AppWidgetManager, id: Int) {
        val v = RemoteViews(ctx.packageName, R.layout.widget_today)
        val c = Calendar.getInstance()
        v.setTextViewText(R.id.t_date, "${DAYS[c.get(Calendar.DAY_OF_WEEK) - 1].uppercase()}  ${c.get(Calendar.DAY_OF_MONTH)}.${c.get(Calendar.MONTH) + 1}.")
        v.setOnClickPendingIntent(R.id.w_root, openApp(ctx))

        val d = load(ctx)
        if (d == null || d.optLong("updated") == 0L) {
            empty(v, "<d_>", "Otvori dnevnikd da se podaci učitaju.")
            v.setTextViewText(R.id.t_count, "")
            v.setProgressBar(R.id.t_progress, 100, 0, false)
            mgr.updateAppWidget(id, v)
            return
        }
        v.setTextViewText(R.id.t_updated, "SYNC " + SimpleDateFormat("HH:mm", Locale.US).format(Date(d.optLong("updated") * 1000)))

        val lessons = dayLessons(d, today())
        if (lessons.isEmpty()) {
            empty(v, "Slobodno", nextSchoolDay(d))
            v.setTextViewText(R.id.t_count, "")
            v.setProgressBar(R.id.t_progress, 100, 0, false)
            mgr.updateAppWidget(id, v)
            return
        }

        // state of every lesson right now
        val now = nowHm()
        val states = lessons.map { l ->
            when {
                l.optBoolean("cancelled") -> St.CANCELLED
                l.optString("end") <= now -> St.PAST
                l.optString("start") <= now -> St.NOW
                else -> St.LATER
            }
        }.toMutableList()
        states.indexOfFirst { it == St.LATER }.takeIf { it >= 0 }?.let { states[it] = St.NEXT }
        val hasNow = St.NOW in states

        // header: done / total + day progress
        val total = states.count { it != St.CANCELLED }
        val done = states.count { it == St.PAST }
        val count = SpannableStringBuilder()
        if (total > 0 && done == total) count.add("✓ ", OK).add("$done/$total", OK, bold = true)
        else count.add("$done", EMBER2, bold = true).add("/$total", MUTED)
        v.setTextViewText(R.id.t_count, count)
        val pct = if (total == 0) 0 else ((done + if (hasNow) 0.5 else 0.0) * 100 / total).toInt()
        v.setProgressBar(R.id.t_progress, 100, pct, false)

        // how many rows fit: full rows (name + times) if possible, else compact, else a window around "now"
        val opts = mgr.getAppWidgetOptions(id)
        val hDp = opts.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT).takeIf { it > 0 } ?: 180
        val wDp = opts.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH).takeIf { it > 0 } ?: 250
        val avail = hDp - 66
        val n = lessons.size
        val compact = n * 45 > avail
        val fit = if (compact) (avail / 34).coerceIn(1, n) else n
        val focus = states.indexOfFirst { it == St.NOW || it == St.NEXT || it == St.LATER }.let { if (it < 0) n - 1 else it }
        val from = (focus - 1).coerceAtLeast(0).coerceAtMost(n - fit)
        val until = from + fit
        val showTeacher = wDp >= 200

        v.removeAllViews(R.id.t_list)
        for (i in from until until) v.addView(R.id.t_list, row(ctx, lessons[i], states[i], hasNow, compact, showTeacher))

        val more = SpannableStringBuilder()
        if (from > 0) more.add("▲ $from ranije", FAINT)
        if (until < n) { if (more.isNotEmpty()) more.append("   "); more.add("▼ ${n - until} kasnije", FAINT) }
        v.setTextViewText(R.id.t_more, more)

        mgr.updateAppWidget(id, v)
    }

    private fun row(ctx: Context, l: JSONObject, st: St, hasNow: Boolean, compact: Boolean, showTeacher: Boolean): RemoteViews {
        val r = RemoteViews(ctx.packageName, R.layout.widget_today_row)
        val start = l.optString("start")
        val end = l.optString("end")
        val course = l.optString("course")

        r.setInt(R.id.r_root, "setBackgroundResource", when (st) {
            St.NOW -> R.drawable.wt_row_now
            St.PAST -> R.drawable.wt_row_past
            St.CANCELLED -> R.drawable.wt_row_cancel
            else -> R.drawable.wt_row
        })

        r.setTextViewText(R.id.r_idx, l.optInt("order").toString())
        r.setInt(R.id.r_idx, "setBackgroundResource", if (st == St.NOW) R.drawable.wt_idx_now else R.drawable.wt_idx)
        r.setTextColor(R.id.r_idx, when (st) { St.NOW -> ON_EMBER; St.NEXT -> EMBER2; St.LATER -> MUTED; else -> FAINT })

        r.setTextViewText(R.id.r_name, SpannableStringBuilder().add(course,
            when (st) { St.PAST, St.CANCELLED -> FAINT; else -> TEXT }, strike = st == St.CANCELLED))

        if (compact) {
            r.setViewVisibility(R.id.r_sub, View.GONE)
        } else {
            val timeColor = when (st) { St.NOW -> EMBER2; St.PAST, St.CANCELLED -> FAINT; else -> MUTED }
            val sub = SpannableStringBuilder().add(start, timeColor).add("–", FAINT).add(end, timeColor)
            val teacher = l.optString("teacher")
            if (showTeacher && teacher.isNotBlank()) sub.add("  ·  ", FAINT).add(teacher, if (st == St.PAST || st == St.CANCELLED) FAINT else MUTED)
            r.setTextViewText(R.id.r_sub, sub)
        }

        val tag = when (st) {
            St.NOW -> Triple("SADA", EMBER2, R.drawable.wt_chip_now)
            St.CANCELLED -> Triple("OTKAZAN", DANGER, R.drawable.wt_chip_cancel)
            St.NEXT -> Triple(if (hasNow) "ZATIM" else "SLJEDEĆI", MUTED, R.drawable.wt_chip_next)
            else -> null
        }
        if (tag != null) {
            r.setViewVisibility(R.id.r_tag, View.VISIBLE)
            r.setTextViewText(R.id.r_tag, tag.first)
            r.setTextColor(R.id.r_tag, tag.second)
            r.setInt(R.id.r_tag, "setBackgroundResource", tag.third)
        }
        // compact rows lose the time line, so keep the start time on the right
        if (compact && st != St.NOW && st != St.CANCELLED) {
            r.setViewVisibility(R.id.r_time, View.VISIBLE)
            r.setTextViewText(R.id.r_time, start)
            r.setTextColor(R.id.r_time, if (st == St.NEXT) EMBER2 else FAINT)
        }
        return r
    }

    private fun empty(v: RemoteViews, big: String, sub: CharSequence) {
        v.setViewVisibility(R.id.t_list, View.GONE)
        v.setViewVisibility(R.id.t_empty, View.VISIBLE)
        v.setTextViewText(R.id.t_empty_big, big)
        v.setTextViewText(R.id.t_empty_sub, sub)
    }

    /** "Pon 08:00 · Matematika" for the next day that has lessons, or a plain note. */
    private fun nextSchoolDay(d: JSONObject): CharSequence {
        val t = today()
        val next = d.optJSONArray("days")?.objects()?.filter { it.optString("date") > t }?.sortedBy { it.optString("date") }
            ?.firstNotNullOfOrNull { day -> day.optJSONArray("lessons")?.objects()?.firstOrNull { !it.optBoolean("cancelled") }?.let { day to it } }
            ?: return SpannableStringBuilder().add("Nema časova danas.", MUTED)
        val (day, l) = next
        val c = Calendar.getInstance().apply { time = SimpleDateFormat("yyyy-MM-dd", Locale.US).parse(day.optString("date"))!! }
        return SpannableStringBuilder().add("dalje ", FAINT)
            .add("${DAYS[c.get(Calendar.DAY_OF_WEEK) - 1]} ${l.optString("start")}", EMBER2, bold = true)
            .add("  ${l.optString("course")}", MUTED)
    }

    /** Redraw at the next lesson start/end (or just after midnight) so "SADA" moves on its own. */
    private fun scheduleTick(ctx: Context) {
        val d = load(ctx)
        val now = nowHm()
        val next = d?.let { dayLessons(it, today()) }.orEmpty()
            .flatMap { listOf(it.optString("start"), it.optString("end")) }
            .filter { it.length == 5 && it > now }.minOrNull()
        val at = Calendar.getInstance().apply {
            set(Calendar.SECOND, 5); set(Calendar.MILLISECOND, 0)
            if (next != null) {
                set(Calendar.HOUR_OF_DAY, next.substring(0, 2).toInt()); set(Calendar.MINUTE, next.substring(3, 5).toInt())
            } else {
                add(Calendar.DAY_OF_YEAR, 1); set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 1)
            }
        }
        val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        am.setWindow(AlarmManager.RTC, at.timeInMillis, 60_000, tickIntent(ctx))
    }

    private fun tickIntent(ctx: Context): PendingIntent {
        val ids = AppWidgetManager.getInstance(ctx).getAppWidgetIds(ComponentName(ctx, TodayWidget::class.java))
        val i = Intent(ctx, TodayWidget::class.java).setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE).putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids)
        return PendingIntent.getBroadcast(ctx, 1, i, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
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
        val body = SpannableStringBuilder()
            .add("opravdani", OK).add(" · ", FAINT).add("neopravdani", if (un > 0) DANGER else MUTED).add(" · ", FAINT).add("neriješeni", WARN)
        // vladanje outlook (from the app's settings steps): warn colours when close or already lower
        val conduct = d.optString("conduct")
        if (conduct.isNotBlank()) {
            val sev = d.optInt("conduct_sev")
            body.append("\n").add(if (sev > 0) "! " else "", if (sev == 2) DANGER else WARN, bold = true)
                .add(conduct, when (sev) { 2 -> DANGER; 1 -> WARN; else -> MUTED }, bold = sev > 0)
        }
        v.setTextViewText(R.id.w_body, body)
    }
}
