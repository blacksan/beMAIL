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
import androidx.compose.ui.platform.LocalContext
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
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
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
    onPrivacy: () -> Unit,
    onLicences: () -> Unit,
    onNotifications: () -> Unit,
    /** What there is to say about a newer version. */
    updateStatus: String,
    onUpdate: () -> Unit,
) {
    val settings by viewModel.settings.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    HidingTopBarScaffold(
        listState = listState,
        topBar = {
            PillTopBar(
                "More",
                subtitle = "Settings and about",
                navigation = { TintedIcon(BeIcons.Mail, scheme.primary, size = 52.dp, iconSize = 28.dp) },
            )
        },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            item {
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
                        title = "Check for updates",
                        subtitle = updateStatus,
                        onClick = onUpdate,
                        leading = { TintedIcon(BeIcons.Downloads, scheme.primary) },
                    )
                }
            }
            item {
                SectionLabel("About")
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    CardRow(
                        title = "beMAIL $version",
                        subtitle = "Mail goes only between this phone and your servers",
                        leading = { TintedIcon(BeIcons.About, scheme.primary) },
                    )
                    RowDivider()
                    CardRow(
                        title = "Privacy",
                        subtitle = "What leaves this phone and what is stored",
                        onClick = onPrivacy,
                        leading = { TintedIcon(BeIcons.Lock, scheme.primary) },
                    )
                    RowDivider()
                    CardRow(
                        title = "Licences",
                        subtitle = "Open source parts of beMAIL",
                        onClick = onLicences,
                        leading = { TintedIcon(BeIcons.Options, scheme.primary) },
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

private fun android.content.Context.asset(path: String): String =
    assets.open(path).bufferedReader().use { it.readText() }

private val PRIVACY = listOf(
    "Where your mail goes" to
        "Only between this phone and the mail servers you set up, over encrypted connections. When you add an account, " +
        "beMAIL may also ask your address’s own domain for its server settings. There is no beMAIL server.",
    "No tracking" to
        "No analytics, no advertising and no crash reporting. Pictures from the internet in a message are only loaded " +
        "if you ask, because loading them tells the sender you opened it.",
    "Updates" to
        "When you open beMAIL it asks GitHub, where beMAIL is published, whether there is a newer version, at most once an " +
        "hour. GitHub sees your internet address, as any website does, and nothing about you or your mail. You can turn " +
        "this off under More.",
    "What is stored" to
        "Mail, attachments and drafts are kept in the app’s private storage, which other apps cannot read. They are not " +
        "encrypted by beMAIL itself; your phone’s storage encryption protects them when it is locked after a restart. " +
        "Passwords are encrypted with a key held by Android’s Keystore. Nothing is included in Android backups.",
    "Setting up another device" to
        "The code beMAIL shows for another device holds your addresses, names and mail server settings, never a password. " +
        "The camera is used only to scan such a code; the picture is not saved or sent.",
    "Removing it" to
        "Removing an account deletes its password and mail from this phone. Uninstalling beMAIL deletes everything it " +
        "stored. Neither changes the mail on your server.",
)

@Composable
fun PrivacyScreen(onBack: () -> Unit) {
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar("Privacy", navigation = { PillIconButton(LineIcons.Back, "Back", onBack) }) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            PRIVACY.forEach { (title, text) ->
                item {
                    SectionLabel(title)
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        Text(text, Modifier.padding(16.dp), style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface)
                    }
                }
            }
        }
    }
}

@Composable
fun LicencesScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    val entries = androidx.compose.runtime.remember {
        listOf(
            "Outfit typeface, SIL Open Font License 1.1" to context.asset("licenses/outfit-OFL.txt"),
            "AndroidX, Jetpack Compose, Material 3, WorkManager, Kotlin, kotlinx.coroutines and kotlinx.serialization, " +
                "Java Native Access (used under Apache 2.0), CameraX, ZXing and rustls-platform-verifier, Apache License 2.0" to
                context.asset("licenses/apache-2.0.txt"),
            "Rust parts of the mail engine" to context.asset("licenses/rust.txt"),
        )
    }
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar("Licences", navigation = { PillIconButton(LineIcons.Back, "Back", onBack) }) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            entries.forEach { (title, text) ->
                // One card per notice: the Rust file alone is hundreds of kilobytes.
                val notices = text.split("\n----\n")
                items(notices.size) { i ->
                    if (i == 0) SectionLabel(
                        when {
                            title.startsWith("Outfit") -> "Font"
                            title.startsWith("Rust") -> "Mail engine"
                            else -> "Libraries"
                        },
                    )
                    AppCard(Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (i == 0) Text(title, style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
                            Text(notices[i].trim(), style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }
    }
}
