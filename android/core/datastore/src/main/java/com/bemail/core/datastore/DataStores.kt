package com.bemail.core.datastore

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.emptyPreferences
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import com.bemail.core.data.DraftRepository
import com.bemail.core.data.SettingsRepository
import com.bemail.core.model.Draft
import com.bemail.core.model.Settings
import com.bemail.core.model.ThemeMode
import java.io.IOException
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

private val Context.settingsStore: DataStore<Preferences> by preferencesDataStore("settings")
private val Context.engineDraftStore: DataStore<Preferences> by preferencesDataStore("engine_drafts")

private fun DataStore<Preferences>.safeData(): Flow<Preferences> =
    data.catch { if (it is IOException) emit(emptyPreferences()) else throw it }

class DataStoreSettingsRepository(context: Context) : SettingsRepository {
    private val store = context.applicationContext.settingsStore
    private val theme = stringPreferencesKey("theme")
    private val wallpaper = booleanPreferencesKey("wallpaper_colors")
    private val minutes = intPreferencesKey("check_minutes")
    private val update = booleanPreferencesKey("auto_update")
    private val directory = booleanPreferencesKey("search_directory")

    override val settings: Flow<Settings> = store.safeData().map { p ->
        Settings(
            themeMode = ThemeMode.entries.firstOrNull { it.name == p[theme] } ?: ThemeMode.SYSTEM,
            wallpaperColors = p[wallpaper] ?: false,
            checkMinutes = p[minutes] ?: 15,
            autoUpdate = p[update] ?: true,
            searchDirectory = p[directory] ?: true,
        )
    }

    override suspend fun setThemeMode(mode: ThemeMode) {
        store.edit { it[theme] = mode.name }
    }

    override suspend fun setWallpaperColors(enabled: Boolean) {
        store.edit { it[wallpaper] = enabled }
    }

    override suspend fun setCheckMinutes(minutes: Int) {
        store.edit { it[this.minutes] = minutes }
    }

    override suspend fun setAutoUpdate(enabled: Boolean) {
        store.edit { it[update] = enabled }
    }

    override suspend fun setSearchDirectory(enabled: Boolean) {
        store.edit { it[directory] = enabled }
    }
}

/** Drafts survive the process. They hold what the user typed, and backup is off for the whole app. */
class DataStoreDraftRepository(context: Context) : DraftRepository {
    private val store = context.applicationContext.engineDraftStore
    private val key = stringPreferencesKey("drafts")
    private val json = Json { ignoreUnknownKeys = true }
    private val serializer = ListSerializer(Draft.serializer())

    private fun decode(p: Preferences): List<Draft> =
        p[key]?.let { runCatching { json.decodeFromString(serializer, it) }.getOrNull() }.orEmpty()

    override fun observeDrafts(): Flow<List<Draft>> = store.safeData().map(::decode)

    override suspend fun get(id: String): Draft? = observeDrafts().first().firstOrNull { it.id == id }

    override suspend fun save(draft: Draft) {
        store.edit { p -> p[key] = json.encodeToString(serializer, decode(p).filterNot { it.id == draft.id } + draft) }
    }

    override suspend fun delete(id: String) {
        store.edit { p -> p[key] = json.encodeToString(serializer, decode(p).filterNot { it.id == id }) }
    }
}
