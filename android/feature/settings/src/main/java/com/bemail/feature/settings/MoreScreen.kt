package com.bemail.feature.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.SettingsRepository
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillChip
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.theme.supportsDynamicTheming
import com.bemail.core.model.Settings
import com.bemail.core.model.ThemeMode
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

class SettingsViewModel(private val repository: SettingsRepository) : ViewModel() {
    val settings = repository.settings.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), Settings())

    fun setTheme(mode: ThemeMode) {
        viewModelScope.launch { repository.setThemeMode(mode) }
    }

    fun setWallpaperColors(on: Boolean) {
        viewModelScope.launch { repository.setWallpaperColors(on) }
    }

    fun setSearchDirectory(on: Boolean) {
        viewModelScope.launch { repository.setSearchDirectory(on) }
    }

    fun setAutoUpdate(on: Boolean) {
        viewModelScope.launch { repository.setAutoUpdate(on) }
    }

    fun setCheckMinutes(minutes: Int) {
        viewModelScope.launch { repository.setCheckMinutes(minutes) }
    }
}

private val CHECKS = listOf(0 to "Off", 15 to "15 min", 30 to "30 min", 60 to "1 hour")

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MoreScreen(
    viewModel: SettingsViewModel,
    version: String,
    onNotifications: () -> Unit,
    /** What there is to say about a newer version. */
    updateStatus: String,
    onUpdate: () -> Unit,
    /** How the calendars are doing, such as "2 shown · up to date". */
    calendarSummary: String,
    onCalendars: () -> Unit,
    /** Null where the home screen takes no widgets from apps. */
    onAddWidget: (() -> Unit)?,
    /** The first section, which belongs to another feature. */
    accounts: @Composable () -> Unit,
) {
    val settings by viewModel.settings.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    HidingTopBarScaffold(
        listState = listState,
        topBar = {
            PillTopBar(
                "More",
                subtitle = "Settings",
                navigation = { TintedIcon(BeIcons.Mail, scheme.primary, size = 52.dp, iconSize = 28.dp) },
            )
        },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize().testTag("moreList"), state = listState, contentPadding = padding) {
            item(key = "accounts") { accounts() }
            item(key = "calendar") {
                SectionLabel("Calendar")
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    CardRow(
                        title = "Calendars",
                        subtitle = calendarSummary,
                        onClick = onCalendars,
                        leading = { TintedIcon(BeIcons.Calendar, scheme.primary) },
                    )
                    if (onAddWidget != null) {
                        RowDivider()
                        CardRow(
                            title = "Add to the home screen",
                            subtitle = "A widget with your coming events",
                            onClick = onAddWidget,
                            leading = { TintedIcon(BeIcons.Add, scheme.primary) },
                        )
                    }
                }
            }
            item(key = "appearance") {
                SectionLabel("Appearance")
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
                        Text("Theme", style = MaterialTheme.typography.titleMedium, color = scheme.onSurface)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            listOf(ThemeMode.SYSTEM to "System", ThemeMode.LIGHT to "Light", ThemeMode.DARK to "Dark").forEach { (mode, label) ->
                                PillChip(label, settings.themeMode == mode, { viewModel.setTheme(mode) })
                            }
                        }
                    }
                    if (supportsDynamicTheming()) {
                        RowDivider()
                        SwitchRow("Wallpaper colours", "Off keeps the beMAIL colours", settings.wallpaperColors, viewModel::setWallpaperColors)
                    }
                }
            }
            item(key = "mail") {
                SectionLabel("New mail")
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    Column(Modifier.padding(horizontal = 16.dp, vertical = 12.dp)) {
                        Text("Check in the background", style = MaterialTheme.typography.titleMedium, color = scheme.onSurface)
                        Text(
                            "Android decides the exact time, and may wait longer to save battery. While beMAIL is open, " +
                                "mail arrives as it comes.",
                            style = MaterialTheme.typography.bodySmall,
                            color = scheme.onSurfaceVariant,
                        )
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            CHECKS.forEach { (minutes, label) ->
                                PillChip(label, settings.checkMinutes == minutes, { viewModel.setCheckMinutes(minutes) })
                            }
                        }
                    }
                    RowDivider()
                    CardRow(
                        title = "Notifications",
                        subtitle = "One category for each account",
                        onClick = onNotifications,
                        leading = { TintedIcon(BeIcons.Inbox, scheme.primary) },
                    )
                }
            }
            item(key = "writing") {
                SectionLabel("Writing")
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    SwitchRow(
                        "Suggest from the directory",
                        "What you type in To, Cc and Bcc is looked up on the mail server you send from, if it is a Zimbra server",
                        settings.searchDirectory,
                        viewModel::setSearchDirectory,
                    )
                }
            }
            item(key = "updates") {
                SectionLabel("Updates")
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    SwitchRow(
                        "Update automatically",
                        "Asks GitHub for a new version when you open beMAIL, and downloads it on Wi-Fi",
                        settings.autoUpdate,
                        viewModel::setAutoUpdate,
                    )
                    RowDivider()
                    CardRow(
                        title = "beMAIL $version",
                        subtitle = updateStatus,
                        onClick = onUpdate,
                        leading = { TintedIcon(BeIcons.Downloads, scheme.primary) },
                    )
                }
            }
        }
    }
}

@Composable
private fun SwitchRow(title: String, text: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Row(
        Modifier.toggleable(value = on, role = Role.Switch, onValueChange = onChange).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = scheme.onSurface)
            Text(text, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
        }
        Switch(checked = on, onCheckedChange = null)
    }
}
