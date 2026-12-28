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
import com.bemail.core.designsystem.component.Tag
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
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun MoreScreen(viewModel: SettingsViewModel, version: String, onLicences: () -> Unit) {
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
                        Row(
                            Modifier
                                .toggleable(value = settings.wallpaperColors, role = Role.Switch, onValueChange = viewModel::setWallpaperColors)
                                .padding(horizontal = 16.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(14.dp),
                        ) {
                            Column(Modifier.weight(1f)) {
                                Text("Wallpaper colours", style = MaterialTheme.typography.titleMedium, color = scheme.onSurface)
                                Text("Off keeps the beMAIL colours", style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
                            }
                            Switch(checked = settings.wallpaperColors, onCheckedChange = null)
                        }
                    }
                }
            }
            item {
                SectionLabel("About")
                AppCard(Modifier.padding(horizontal = 16.dp)) {
                    CardRow(
                        title = "beMAIL $version",
                        subtitle = "This version shows example mail and connects to no server",
                        leading = { TintedIcon(BeIcons.About, scheme.primary) },
                        trailing = { Tag("Demo mail", scheme.secondary) },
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

private fun android.content.Context.asset(path: String): String =
    assets.open(path).bufferedReader().use { it.readText() }

@Composable
fun LicencesScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    val entries = androidx.compose.runtime.remember {
        listOf(
            "Outfit typeface, SIL Open Font License 1.1" to context.asset("licenses/outfit-OFL.txt"),
            "AndroidX, Jetpack Compose, Material 3, Kotlin, kotlinx.coroutines and kotlinx.serialization, Apache License 2.0" to
                context.asset("licenses/apache-2.0.txt"),
        )
    }
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar("Licences", navigation = { PillIconButton(LineIcons.Back, "Back", onBack) }) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            entries.forEach { (title, text) ->
                item {
                    SectionLabel(if (title.startsWith("Outfit")) "Font" else "Libraries")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(title, style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
                            Text(text, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }
    }
}
