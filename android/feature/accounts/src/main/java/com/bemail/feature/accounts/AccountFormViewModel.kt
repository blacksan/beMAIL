package com.bemail.feature.accounts

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.AccountManager
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AddStage
import com.bemail.core.model.MailFailure
import com.bemail.core.model.Validation
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class AccountFormState(
    val form: AccountForm = AccountForm(),
    val editing: Boolean = false,
    val loading: Boolean = false,
    /** Signing in and saving. */
    val busy: Boolean = false,
    val stage: AddStage? = null,
    val error: String? = null,
    val passwordError: Boolean = false,
    /** Added, saved or removed: the screen can close. */
    val done: Boolean = false,
)

/** Behind adding an account and, with [accountId], changing or removing one. */
class AccountFormViewModel(
    private val manager: AccountManager,
    private val repository: MailRepository,
    private val messenger: Messenger,
    /** Outlives the screen: an account being added is finished even if the screen is left. */
    private val scope: CoroutineScope,
    private val accountId: String? = null,
    initial: AccountForm = AccountForm(),
) : ViewModel() {
    private val _state = MutableStateFlow(AccountFormState(initial, editing = accountId != null, loading = accountId != null))
    val state: StateFlow<AccountFormState> = _state.asStateFlow()
    private var askedDomain: String? = null

    init {
        if (accountId != null) {
            viewModelScope.launch {
                try {
                    val setup = manager.setup(accountId)
                    _state.update {
                        if (setup == null) it.copy(loading = false, done = true)
                        else it.copy(form = AccountForm.of(setup), loading = false)
                    }
                } catch (e: MailFailure) {
                    _state.update { it.copy(loading = false, error = e.message) }
                }
            }
        }
    }

    fun edit(change: (AccountForm) -> AccountForm) =
        _state.update { if (it.busy) it else it.copy(form = change(it.form), error = null, passwordError = false) }

    /** Asks the address's own domain for its settings, once, when a new address has been typed. */
    fun discover() {
        if (accountId != null || !state.value.form.suggested) return
        val email = state.value.form.email.trim()
        val domain = Validation.domainOf(email) ?: return
        if (domain == askedDomain) return
        askedDomain = domain
        viewModelScope.launch {
            val found = try {
                manager.discover(email)
            } catch (e: MailFailure) {
                null
            } ?: return@launch
            _state.update {
                if (it.busy || Validation.domainOf(it.form.email) != domain) it else it.copy(form = it.form.discovered(found))
            }
        }
    }

    /**
     * Signs in to both servers and saves. [password] is null when editing to keep the stored one; it is wiped here
     * whatever happens.
     */
    fun connect(password: ByteArray?) {
        val current = state.value
        val form = current.form
        val missing = accountId == null && (password == null || password.isEmpty())
        if (current.busy || current.loading || !form.isValid || missing) {
            password?.fill(0)
            _state.update { it.copy(form = it.form.copy(submitted = true), passwordError = missing) }
            return
        }
        _state.update { it.copy(busy = true, error = null, stage = null, passwordError = false) }
        scope.launch {
            try {
                if (accountId == null) {
                    val twice = repository.observeAccounts().first()
                        .any { it.email.equals(form.email.trim(), ignoreCase = true) && it.kind == form.protocol }
                    if (twice) {
                        _state.update { it.copy(busy = false, error = "This account is already added") }
                        return@launch
                    }
                    manager.add(form.toSetup(), password!!) { stage -> _state.update { it.copy(stage = stage) } }
                    messenger.show("Account added")
                } else {
                    manager.update(accountId, form.toSetup(), password?.takeIf { it.isNotEmpty() })
                    messenger.show("Account saved")
                }
                _state.update { it.copy(busy = false, done = true) }
            } catch (e: MailFailure) {
                _state.update { it.copy(busy = false, stage = null, error = e.message) }
            } finally {
                password?.fill(0)
            }
        }
    }

    fun remove() {
        val id = accountId ?: return
        if (state.value.busy) return
        _state.update { it.copy(busy = true, error = null) }
        scope.launch {
            try {
                manager.remove(id)
                messenger.show("Account removed")
                _state.update { it.copy(busy = false, done = true) }
            } catch (e: MailFailure) {
                _state.update { it.copy(busy = false, error = e.message) }
            }
        }
    }

    /** Whether removing it loses mail: POP3 that does not leave mail on the server. */
    val onlyCopy: Boolean get() = state.value.form.run { protocol == AccountKind.POP3 && !leaveOnServer }
}
