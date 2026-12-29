package com.bemail.feature.transfer

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.AccountManager
import com.bemail.core.data.MailRepository
import com.bemail.core.data.SettingsRepository
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.MailFailure
import com.bemail.core.model.Settings
import com.bemail.core.model.Transfer
import com.bemail.core.model.TransferCode
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class ShareState(
    val loading: Boolean = true,
    val accounts: List<AccountSetup> = emptyList(),
    /** Positions in [accounts] of those left out of the code. */
    val left: Set<Int> = emptySet(),
    /** Null when nothing is chosen, or more than one code can hold. */
    val code: String? = null,
    val tooMany: Boolean = false,
    val error: String? = null,
) {
    val chosen: Int get() = accounts.size - left.size
}

/** Behind the screen that shows the code. */
class ShareViewModel(
    repository: MailRepository,
    manager: AccountManager,
    settings: SettingsRepository,
) : ViewModel() {
    private val _state = MutableStateFlow(ShareState())
    val state: StateFlow<ShareState> = _state
    private var own = Settings()

    init {
        viewModelScope.launch {
            try {
                own = settings.settings.first()
                val accounts = repository.observeAccounts().first().mapNotNull { manager.setup(it.id) }
                _state.update { coded(it.copy(loading = false, accounts = accounts)) }
            } catch (e: MailFailure) {
                _state.update { it.copy(loading = false, error = e.message) }
            }
        }
    }

    fun toggle(position: Int) = _state.update {
        coded(it.copy(left = if (position in it.left) it.left - position else it.left + position))
    }

    private fun coded(state: ShareState): ShareState {
        val chosen = state.accounts.filterIndexed { i, _ -> i !in state.left }
        if (chosen.isEmpty()) return state.copy(code = null, tooMany = false)
        val code = TransferCode.encode(Transfer(chosen, own))
        val fits = code.length <= TransferCode.MAX_LENGTH
        return state.copy(code = code.takeIf { fits }, tooMany = !fits)
    }
}

data class ImportLine(val setup: AccountSetup, val added: Boolean)

data class ImportState(
    val lines: List<ImportLine> = emptyList(),
    val settings: Settings? = null,
    val settingsUsed: Boolean = false,
    /** The code cannot be used, and why. */
    val problem: String? = null,
) {
    val left: Int get() = lines.count { !it.added }
}

internal fun problemOf(result: TransferCode.Result): String? = when (result) {
    is TransferCode.Result.Read -> null
    TransferCode.Result.NotOurs -> "This is not a beMAIL code. On the other device, open Accounts and then Set up another device."
    TransferCode.Result.Newer -> "This code was made by a newer beMAIL. Update beMAIL on this device first."
    TransferCode.Result.Damaged -> "This code is damaged. Show it again on the other device."
}

/** Behind the screen that lists what a scanned code holds. Nothing is added without its password being typed here. */
class ImportViewModel(
    code: String,
    repository: MailRepository,
    private val settings: SettingsRepository,
) : ViewModel() {
    private val result = TransferCode.decode(code)
    private val transfer = (result as? TransferCode.Result.Read)?.transfer
    private val used = MutableStateFlow(false)

    val state: StateFlow<ImportState> = combine(repository.observeAccounts().map { all -> all.map { it.email.lowercase() to it.kind } }, used) { own, used ->
        ImportState(
            lines = transfer?.accounts.orEmpty().map { ImportLine(it, (it.email.lowercase() to it.kind) in own) },
            settings = transfer?.settings,
            settingsUsed = used,
            problem = problemOf(result),
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), ImportState(problem = problemOf(result)))

    fun useSettings() {
        val wanted = transfer?.settings ?: return
        viewModelScope.launch {
            settings.setThemeMode(wanted.themeMode)
            settings.setWallpaperColors(wanted.wallpaperColors)
            settings.setCheckMinutes(wanted.checkMinutes)
            used.value = true
        }
    }
}

internal val AccountSetup.label: String get() = name.ifBlank { email }

internal val AccountSetup.protocol: String get() = if (kind == AccountKind.POP3) "POP3" else "IMAP"
