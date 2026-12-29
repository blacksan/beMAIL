package com.bemail.core.testing

import com.bemail.core.data.DraftRepository
import com.bemail.core.data.SettingsRepository
import com.bemail.core.model.Draft
import com.bemail.core.model.Settings
import com.bemail.core.model.ThemeMode
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update

class InMemoryDraftRepository : DraftRepository {
    private val drafts = MutableStateFlow<Map<String, Draft>>(emptyMap())
    override fun observeDrafts(): Flow<List<Draft>> = drafts.map { it.values.toList() }
    override suspend fun get(id: String): Draft? = drafts.value[id]
    override suspend fun save(draft: Draft) = drafts.update { it + (draft.id to draft) }
    override suspend fun delete(id: String) = drafts.update { it - id }
}

class InMemorySettingsRepository(initial: Settings = Settings()) : SettingsRepository {
    private val state = MutableStateFlow(initial)
    override val settings: Flow<Settings> = state
    override suspend fun setThemeMode(mode: ThemeMode) = state.update { it.copy(themeMode = mode) }
    override suspend fun setWallpaperColors(enabled: Boolean) = state.update { it.copy(wallpaperColors = enabled) }
    override suspend fun setCheckMinutes(minutes: Int) = state.update { it.copy(checkMinutes = minutes) }
    override suspend fun setAutoUpdate(enabled: Boolean) = state.update { it.copy(autoUpdate = enabled) }
    override suspend fun setSearchDirectory(enabled: Boolean) = state.update { it.copy(searchDirectory = enabled) }
}
