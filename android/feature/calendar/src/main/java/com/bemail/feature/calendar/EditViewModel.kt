package com.bemail.feature.calendar

import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.CalendarRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.CalendarInfo
import com.bemail.core.model.EditScope
import com.bemail.core.model.MailFailure
import java.time.Clock
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json

private const val FORM = "form"
private const val ORIGINAL = "original"

/** What the editor was opened for: [eventId] of null makes a new event on [day]. */
data class EditArgs(val eventId: Long?, val occurrence: Long, val scope: EditScope, val day: LocalDate?)

/** A calendar that can be written to, with its account's address. */
data class CalendarChoice(val calendar: CalendarInfo, val account: String)

data class EditUiState(
    /** Null while the event is read. */
    val form: EditForm? = null,
    val choices: List<CalendarChoice> = emptyList(),
    val today: LocalDate,
    /** Only this occurrence is changed, so the repeat stays. */
    val onlyThis: Boolean = false,
    /** An event that exists stays in its calendar. */
    val existing: Boolean = false,
    /** The rule in words, shown for one the editor cannot express. */
    val repeatText: String = "",
    val titleError: String? = null,
    val calendarError: String? = null,
    val error: String? = null,
    val dirty: Boolean = false,
    val saving: Boolean = false,
    /** Waiting for the user to agree that the people invited get an email. */
    val confirmNotify: Boolean = false,
    /** Saved, or nothing to edit: the page closes. */
    val done: Boolean = false,
)

class EditViewModel(
    private val saved: SavedStateHandle,
    private val args: EditArgs,
    private val repository: CalendarRepository,
    private val mail: MailRepository,
    private val messenger: Messenger,
    clock: Clock,
    zone: StateFlow<ZoneId>,
) : ViewModel() {
    private val now = clock.instant().atZone(zone.value)
    private var original: EditForm? = read(ORIGINAL)
    private var notifies = false

    private val _state = MutableStateFlow(EditUiState(today = now.toLocalDate(), onlyThis = args.scope == EditScope.THIS, existing = args.eventId != null))
    val state: StateFlow<EditUiState> = _state.asStateFlow()

    private fun read(key: String): EditForm? = saved.get<String>(key)?.let { Json.decodeFromString(EditForm.serializer(), it) }

    private fun write(key: String, form: EditForm) {
        saved[key] = Json.encodeToString(EditForm.serializer(), form)
    }

    init {
        val zoneNow = zone.value
        viewModelScope.launch {
            try {
                val accounts = mail.observeAccounts().first().associate { it.id to it.email }
                val choices = repository.calendars().filter { it.writable }
                    .sortedByDescending { it.isDefault }
                    .map { CalendarChoice(it, accounts[it.accountId].orEmpty()) }
                val detail = args.eventId?.let {
                    repository.event(it, args.occurrence, zoneNow) ?: run {
                        messenger.show("That event no longer exists")
                        _state.update { s -> s.copy(done = true) }
                        return@launch
                    }
                }
                notifies = detail?.notifiesOthers == true
                val restored = read(FORM)
                val form = restored ?: if (detail != null) {
                    EditForm.of(detail.draft, zoneNow)
                } else {
                    EditForm.new(args.day ?: now.toLocalDate(), now.toLocalDateTime(), zoneNow, choices.firstOrNull()?.calendar?.id ?: 0)
                }
                if (original == null) {
                    original = form
                    write(ORIGINAL, form)
                }
                write(FORM, form)
                _state.update {
                    it.copy(form = form, choices = choices, repeatText = detail?.repeatText.orEmpty(), dirty = form != original)
                }
            } catch (e: MailFailure) {
                messenger.show(e.message)
                _state.update { it.copy(done = true) }
            }
        }
    }

    fun edit(change: (EditForm) -> EditForm) {
        val before = _state.value.form ?: return
        val form = change(before)
        write(FORM, form)
        _state.update {
            it.copy(
                form = form,
                dirty = form != original,
                titleError = if (form.title.isBlank()) it.titleError else null,
                calendarError = null,
                error = null,
            )
        }
    }

    fun save(confirmed: Boolean = false) {
        val current = _state.value
        val form = current.form ?: return
        if (current.saving) return
        val titleError = "Enter a title".takeIf { form.title.isBlank() }
        val calendarError = "Choose a calendar".takeIf { current.choices.none { it.calendar.id == form.calendarId } }
        if (titleError != null || calendarError != null) {
            _state.update { it.copy(titleError = titleError, calendarError = calendarError) }
            return
        }
        if (notifies && !confirmed) {
            _state.update { it.copy(confirmNotify = true) }
            return
        }
        _state.update { it.copy(saving = true, confirmNotify = false, error = null) }
        viewModelScope.launch {
            try {
                repository.save(form.toDraft(args.eventId, args.occurrence), args.scope)
                _state.update { it.copy(done = true) }
            } catch (e: MailFailure) {
                _state.update { it.copy(saving = false, error = e.message) }
            }
        }
    }

    fun dismissConfirm() = _state.update { it.copy(confirmNotify = false) }
}
