package com.bemail.app.widget

import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.compose.material3.ColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.ColorFilter
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.appWidgetBackground
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.lazy.LazyColumn
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.color.ColorProvider
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider
import com.bemail.app.ACTION_NEW_EVENT
import com.bemail.app.ACTION_OPEN_CALENDAR
import com.bemail.app.ACTION_OPEN_EVENT
import com.bemail.app.BeMailApplication
import com.bemail.app.EXTRA_EVENT_ID
import com.bemail.app.EXTRA_OCCURRENCE
import com.bemail.app.MainActivity
import com.bemail.app.R
import com.bemail.core.designsystem.theme.appColours
import com.bemail.core.model.ThemeMode
import com.bemail.feature.calendar.AgendaRow
import com.bemail.feature.calendar.dayHeading
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

/** One line: the next event. */
private val LINE = DpSize(110.dp, 40.dp)
private val NARROW = DpSize(130.dp, 110.dp)
private val WIDE = DpSize(230.dp, 110.dp)

/** The coming events on the home screen. */
class AgendaWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Responsive(setOf(LINE, NARROW, WIDE))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val updates = (context.applicationContext as BeMailApplication).container.agenda
        updates.load()
        provideContent {
            val agenda by updates.agenda.collectAsState()
            agenda?.let { AgendaContent(it) }
        }
    }
}

class AgendaWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = AgendaWidget()

    override fun onDisabled(context: Context) {
        super.onDisabled(context)
        (context.applicationContext as BeMailApplication).container.agenda.stop()
    }
}

/** The app's colours, light and dark at once, so that the widget turns with the phone by itself. */
private class Colours(private val day: ColorScheme, private val night: ColorScheme) {
    fun of(role: (ColorScheme) -> Color): ColorProvider = ColorProvider(day = role(day), night = role(night))

    val background = of { it.background }
    val card = of { it.surfaceContainerLow }
    val text = of { it.onSurface }
    val muted = of { it.onSurfaceVariant }
    val primary = of { it.primary }
    val onPrimary = of { it.onPrimary }
}

private fun open(context: Context, action: String): Intent = Intent(context, MainActivity::class.java)
    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
    .setAction(action)

private fun open(context: Context, row: AgendaRow): Intent = open(context, ACTION_OPEN_EVENT)
    .putExtra(EXTRA_EVENT_ID, row.eventId)
    .putExtra(EXTRA_OCCURRENCE, row.occurrence)

/** [still] draws the first events without a list to scroll, for a picture. */
@Composable
internal fun AgendaContent(agenda: Agenda, still: Boolean = false) {
    val context = LocalContext.current
    val dark = appColours(context, darkTheme = true, wallpaper = agenda.wallpaper)
    val light = appColours(context, darkTheme = false, wallpaper = agenda.wallpaper)
    val colours = when (agenda.theme) {
        ThemeMode.SYSTEM -> Colours(light, dark)
        ThemeMode.LIGHT -> Colours(light, light)
        ThemeMode.DARK -> Colours(dark, dark)
    }
    val calendar = actionStartActivity(open(context, ACTION_OPEN_CALENDAR))
    // Rounded by a picture where Android cannot clip to a radius.
    val sheet = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        GlanceModifier.background(colours.background).cornerRadius(24.dp)
    } else {
        GlanceModifier.background(ImageProvider(R.drawable.widget_sheet), colorFilter = ColorFilter.tint(colours.background))
    }
    Box(GlanceModifier.fillMaxSize().appWidgetBackground().then(sheet).clickable(calendar)) {
        if (LocalSize.current.height < NARROW.height) {
            Line(agenda, colours)
        } else {
            Column(GlanceModifier.fillMaxSize().padding(start = 12.dp, top = 8.dp, end = 12.dp)) {
                Header(agenda, colours)
                if (agenda.days.isEmpty()) Nothing(agenda, colours) else Events(agenda, colours, still)
            }
        }
    }
}

private fun LocalDate.inWords(pattern: String): String = DateTimeFormatter.ofPattern(pattern, Locale.getDefault()).format(this)

@Composable
private fun Header(agenda: Agenda, colours: Colours) {
    val context = LocalContext.current
    Row(GlanceModifier.fillMaxWidth().padding(start = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(GlanceModifier.defaultWeight()) {
            Text(agenda.today.inWords("EEEE"), style = TextStyle(colours.text, 18.sp, FontWeight.Bold), maxLines = 1)
            Text(agenda.today.inWords("d MMMM"), style = TextStyle(colours.muted, 13.sp), maxLines = 1)
        }
        if (agenda.canAdd) {
            Box(
                GlanceModifier.size(48.dp).clickable(actionStartActivity(open(context, ACTION_NEW_EVENT))),
                contentAlignment = Alignment.Center,
            ) {
                Image(ImageProvider(R.drawable.widget_dot), null, GlanceModifier.size(40.dp), colorFilter = ColorFilter.tint(colours.primary))
                Image(
                    ImageProvider(R.drawable.widget_add), "New event", GlanceModifier.size(22.dp),
                    colorFilter = ColorFilter.tint(colours.onPrimary),
                )
            }
        }
    }
}

@Composable
private fun Nothing(agenda: Agenda, colours: Colours) {
    Box(GlanceModifier.fillMaxSize().padding(bottom = 12.dp), contentAlignment = Alignment.Center) {
        Text(agenda.nothing, style = TextStyle(colours.muted, 14.sp))
    }
}

private sealed interface Item {
    data class Day(val date: LocalDate) : Item
    data class Event(val row: AgendaRow) : Item
    data object End : Item
}

@Composable
private fun Events(agenda: Agenda, colours: Colours, still: Boolean) {
    val items = agenda.days.flatMap { day -> listOf(Item.Day(day.date)) + day.rows.map(Item::Event) } + Item.End
    if (still) {
        Column(GlanceModifier.fillMaxSize()) { items.take(8).forEach { ItemContent(it, agenda, colours) } }
    } else {
        LazyColumn(GlanceModifier.fillMaxSize()) {
            items(items.size) { ItemContent(items[it], agenda, colours) }
        }
    }
}

@Composable
private fun ItemContent(item: Item, agenda: Agenda, colours: Colours) {
    when (item) {
        is Item.Day -> Text(
            // Today's date is right above.
            if (item.date == agenda.today) "Today" else dayHeading(item.date, agenda.today),
            GlanceModifier.fillMaxWidth().padding(start = 4.dp, top = 8.dp, bottom = 4.dp),
            style = TextStyle(colours.muted, 12.sp, FontWeight.Bold),
            maxLines = 1,
        )
        // The gap lies outside the card, which a margin cannot do here.
        is Item.Event -> Box(GlanceModifier.fillMaxWidth().padding(bottom = 6.dp)) {
            EventCard(item.row, colours, GlanceModifier.clickable(actionStartActivity(open(LocalContext.current, item.row))))
        }
        Item.End -> Spacer(GlanceModifier.height(6.dp))
    }
}

@Composable
private fun EventCard(row: AgendaRow, colours: Colours, modifier: GlanceModifier) {
    val card = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        GlanceModifier.background(colours.card).cornerRadius(16.dp)
    } else {
        GlanceModifier.background(ImageProvider(R.drawable.widget_card), colorFilter = ColorFilter.tint(colours.card))
    }
    Row(
        modifier.then(card).fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(GlanceModifier.width(44.dp)) {
            Text(row.time, style = TextStyle(colours.text, 13.sp, FontWeight.Bold), maxLines = 1)
            Text(row.timeEnd, style = TextStyle(colours.muted, 13.sp), maxLines = 1)
        }
        Bar(row.colour)
        val wide = LocalSize.current.width >= WIDE.width
        Column(GlanceModifier.defaultWeight().padding(start = 10.dp)) {
            Text(row.title, style = TextStyle(colours.text, 14.sp, FontWeight.Medium), maxLines = if (wide) 1 else 2)
            if (wide && row.subtitle.isNotEmpty()) {
                Text(row.subtitle, style = TextStyle(colours.muted, 12.sp), maxLines = 1)
            }
        }
    }
}

@Composable
private fun Bar(colour: Long) {
    val tint = Color(colour)
    Image(
        ImageProvider(R.drawable.widget_bar), null, GlanceModifier.width(4.dp).height(32.dp),
        colorFilter = ColorFilter.tint(ColorProvider(day = tint, night = tint)),
    )
}

/** Too low for a list: the next event, or that there is none. */
@Composable
private fun Line(agenda: Agenda, colours: Colours) {
    val day = agenda.days.firstOrNull()
    // A leave or a holiday lasts all day and would hide the next meeting.
    val row = day?.rows?.let { rows -> rows.firstOrNull { it.timeEnd != "day" } ?: rows.firstOrNull() }
    val tap = if (row == null) GlanceModifier else GlanceModifier.clickable(actionStartActivity(open(LocalContext.current, row)))
    Row(tap.fillMaxSize().padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        if (day == null || row == null) {
            Text(agenda.nothing, style = TextStyle(colours.muted, 13.sp), maxLines = 2)
        } else {
            Bar(row.colour)
            Column(GlanceModifier.defaultWeight().padding(start = 10.dp)) {
                Text(row.title, style = TextStyle(colours.text, 14.sp, FontWeight.Medium), maxLines = 1)
                val time = if (row.timeEnd == "day") "all day" else if (row.time.first().isDigit()) row.time else "${row.time.lowercase()} ${row.timeEnd}"
                Text("${dayHeading(day.date, agenda.today).substringBefore(',')}, $time", style = TextStyle(colours.muted, 12.sp), maxLines = 1)
            }
        }
    }
}
