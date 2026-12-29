package com.bemail.feature.accounts

import android.view.WindowManager
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicSecureTextField
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.R
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.ButtonTone
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.NoteLine
import com.bemail.core.designsystem.component.PillButton
import com.bemail.core.designsystem.component.PillChip
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.component.fieldBorder
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.designsystem.theme.FieldShape
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AddStage
import com.bemail.core.model.Security

@Composable
private fun SetupScreen(
    title: String,
    help: String,
    onBack: () -> Unit,
    bottomBar: (@Composable () -> Unit)? = null,
    content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit,
) {
    val listState = rememberLazyListState()
    var helping by rememberSaveable { mutableStateOf(false) }
    Box(Modifier.fillMaxSize().imePadding()) {
        HidingTopBarScaffold(
            listState = listState,
            extraBottom = if (bottomBar != null) 80.dp else 0.dp,
            topBar = {
                PillTopBar(
                    title,
                    navigation = { PillIconButton(LineIcons.Back, "Back", onBack) },
                    action = { PillIconButton(BeIcons.About, "Help", { helping = true }) },
                )
            },
        ) { padding ->
            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding, content = content)
        }
        if (bottomBar != null) {
            Box(
                Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .background(MaterialTheme.colorScheme.background)
                    .navigationBarsPadding()
                    .padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 16.dp),
            ) { bottomBar() }
        }
    }
    if (helping) Notice("Help", help) { helping = false }
}

@Composable
private fun Notice(title: String, text: String, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        confirmButton = { TextButton(onClick = onDismiss) { Text("OK") } },
        title = { Text(title) },
        text = { Text(text) },
    )
}

@Composable
private fun Letter(letter: String) {
    val primary = MaterialTheme.colorScheme.primary
    Box(Modifier.size(46.dp).background(primary.copy(alpha = 0.14f), CircleShape), contentAlignment = Alignment.Center) {
        Text(letter, style = MaterialTheme.typography.titleLarge.copy(fontWeight = FontWeight.Bold), color = primary)
    }
}

@Composable
fun AddProviderScreen(onBack: () -> Unit, onSignIn: (AccountKind) -> Unit, onOther: (AccountKind) -> Unit, onScan: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    SetupScreen(
        "Add account",
        "Choose where your mail is. With another provider you need its server names, usually filled in for you, and your password.",
        onBack,
    ) {
        item {
            Column(
                Modifier.fillMaxWidth().padding(start = 28.dp, end = 28.dp, top = 12.dp, bottom = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Image(painterResource(R.drawable.ic_mark), contentDescription = "beMAIL logo", Modifier.size(76.dp))
                Text(
                    "Where is your mail?",
                    Modifier.semantics { heading() },
                    style = MaterialTheme.typography.headlineSmall,
                    color = scheme.onSurface,
                    textAlign = TextAlign.Center,
                )
            }
        }
        item {
            SectionLabel("Large providers")
            AppCard(Modifier.padding(horizontal = 16.dp)) {
                CardRow("Gmail", "Gmail and Google Workspace", onClick = { onSignIn(AccountKind.GMAIL) }, leading = { Letter("G") })
                RowDivider()
                CardRow("Outlook", "Outlook.com, Hotmail, Live and Microsoft 365", onClick = { onSignIn(AccountKind.OUTLOOK) }, leading = { Letter("O") })
            }
        }
        item {
            SectionLabel("Sign in with a password")
            AppCard(Modifier.padding(horizontal = 16.dp)) {
                CardRow("Other, IMAP", "Synced on every device", onClick = { onOther(AccountKind.IMAP) }, leading = { TintedIcon(BeIcons.Cloud, scheme.primary) })
                RowDivider()
                CardRow("Other, POP3", "Downloaded and kept on this phone", onClick = { onOther(AccountKind.POP3) }, leading = { TintedIcon(BeIcons.Device, scheme.secondary) })
            }
        }
        item {
            SectionLabel("beMAIL on another device")
            AppCard(Modifier.padding(horizontal = 16.dp)) {
                CardRow("Scan a code", "Copies the settings; you type the password", onClick = onScan, leading = { TintedIcon(BeIcons.Qr, scheme.primary) })
            }
        }
        item { NoteLine(BeIcons.Lock, AppTheme.extended.success, "Your password is encrypted on this phone and only sent to your own mail servers.") }
    }
}

/** Browser sign-in does not exist yet; these screens say so and what works instead. */
@Composable
fun SignInScreen(kind: AccountKind, onBack: () -> Unit, onAppPassword: () -> Unit) {
    val gmail = kind == AccountKind.GMAIL
    val scheme = MaterialTheme.colorScheme
    val links = LocalUriHandler.current
    SetupScreen(
        kind.label,
        "Signing in through the browser is planned. Nothing is opened or sent until you tap a button here.",
        onBack,
        bottomBar = {
            if (gmail) {
                PillButton("Use an app password", onAppPassword, Modifier.fillMaxWidth(), icon = BeIcons.Lock)
            } else {
                PillButton("Back to accounts", onBack, Modifier.fillMaxWidth(), tone = ButtonTone.Tonal)
            }
        },
    ) {
        item {
            AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp)) {
                Column(
                    Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 22.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(
                        if (gmail) "Google sign-in is not available yet" else "Outlook is not available yet",
                        Modifier.semantics { heading() },
                        style = MaterialTheme.typography.headlineSmall,
                        color = scheme.onSurface,
                    )
                    val body = if (gmail) {
                        "beMAIL cannot sign in on Google’s page yet.\n\n" +
                            "If your Google account has 2-step verification, you can use an app password instead, with " +
                            "“Other, IMAP”: incoming imap.gmail.com, port 993, and outgoing smtp.gmail.com, port 465. " +
                            "An app password is a separate 16 letter password that you can remove at Google at any time."
                    } else {
                        "Microsoft no longer accepts passwords from mail apps, and beMAIL cannot sign in on Microsoft’s " +
                            "page yet. Outlook.com, Hotmail and Live accounts have to wait for that."
                    }
                    Text(body, style = MaterialTheme.typography.bodyLarge, color = scheme.onSurfaceVariant)
                    if (gmail) {
                        TextButton(onClick = { runCatching { links.openUri("https://myaccount.google.com/apppasswords") } }) {
                            Text("Create an app password at Google")
                        }
                    }
                }
            }
        }
    }
}

/** The form for an account with a password; also where one is changed or removed. */
@Composable
fun AddAccountScreen(
    viewModel: AccountFormViewModel,
    onBack: () -> Unit,
    onDone: () -> Unit,
    onOpenFolders: (() -> Unit)? = null,
    /** Off only for tests that take pictures of the screen. */
    secure: Boolean = true,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val form = state.form
    // Never saved with the screen's state, and gone with the screen.
    val password = remember { TextFieldState() }
    var removing by rememberSaveable { mutableStateOf(false) }
    if (secure) NoScreenshots()
    LaunchedEffect(state.done) {
        if (state.done) {
            password.clearText()
            password.undoState.clearHistory()
            onDone()
        }
    }
    val connect = {
        val typed = passwordBytes(password.text, form.isGmail)
        viewModel.connect(typed.takeIf { it.isNotEmpty() || !state.editing })
    }
    SetupScreen(
        if (state.editing) "Edit account" else "Other account",
        "Your provider lists its server names, ports and encryption in its help pages.",
        onBack,
        bottomBar = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                state.error?.let {
                    Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error, maxLines = 5)
                }
                if (state.busy) {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            when (state.stage) {
                                AddStage.INCOMING -> "Signing in to ${form.incomingHost}"
                                AddStage.OUTGOING -> "Signing in to ${form.outgoingHost}"
                                AddStage.SAVING -> "Saving the account"
                                null -> "Connecting"
                            },
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        LinearProgressIndicator(Modifier.fillMaxWidth())
                    }
                } else {
                    PillButton(
                        if (state.editing) "Test and save" else "Test and connect",
                        connect,
                        Modifier.fillMaxWidth(),
                        icon = BeIcons.Check,
                    )
                }
            }
        },
    ) {
        if (!state.editing) item(key = "protocol") { Segments(form.protocol) { p -> viewModel.edit { it.withProtocol(p) } } }
        item(key = "who") {
            FormCard {
                Field(
                    "Email address", form.email, { v -> viewModel.edit { it.withEmail(v) } }, KeyboardType.Email,
                    form.emailError, "Enter a full address", enabled = !state.editing, onLeave = viewModel::discover,
                )
                PasswordField(
                    password,
                    label = if (form.isGmail) "App password" else "Password",
                    hint = if (state.editing) "Leave empty to keep the saved one" else "",
                    isError = state.passwordError,
                )
                if (form.isOutlookAddress) {
                    Text(
                        "Microsoft no longer accepts passwords from mail apps, so this address will not connect yet.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                if (form.isGmail) {
                    Text(
                        "Gmail needs an app password, which requires 2-step verification. Your usual password will not work.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Field("Your name, as others see it", form.displayName, { v -> viewModel.edit { it.copy(displayName = v) } }, KeyboardType.Text, false, "")
                Field("Account name in beMAIL", form.name, { v -> viewModel.edit { it.copy(name = v) } }, KeyboardType.Text, false, "")
            }
        }
        item(key = "servers") {
            FormCard {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Field(
                        "Incoming (${form.protocol.label})", form.incomingHost, { v -> viewModel.edit { it.withServers(incomingHost = v) } },
                        KeyboardType.Uri, form.incomingHostError, "Enter a server name", Modifier.weight(1f),
                    )
                    Field(
                        "Port", form.incomingPort, { v -> viewModel.edit { it.copy(incomingPort = v) } },
                        KeyboardType.Number, form.incomingPortError, "1 to 65535", Modifier.width(92.dp),
                    )
                }
                SecurityChoice("Incoming encryption", form.incomingSecurity) { v -> viewModel.edit { it.withIncomingSecurity(v) } }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Field(
                        "Outgoing (SMTP)", form.outgoingHost, { v -> viewModel.edit { it.withServers(outgoingHost = v) } },
                        KeyboardType.Uri, form.outgoingHostError, "Enter a server name", Modifier.weight(1f),
                    )
                    Field(
                        "Port", form.outgoingPort, { v -> viewModel.edit { it.withOutgoingPort(v) } },
                        KeyboardType.Number, form.outgoingPortError, "1 to 65535", Modifier.width(92.dp),
                    )
                }
                SecurityChoice("Outgoing encryption", form.outgoingSecurity) { v -> viewModel.edit { it.withOutgoingSecurity(v) } }
                Field(
                    "User name, if not the address", form.username, { v -> viewModel.edit { it.copy(username = v) } },
                    KeyboardType.Email, false, "",
                )
            }
        }
        item(key = "options") {
            FormCard {
                if (form.protocol == AccountKind.POP3) {
                    Toggle("Leave mail on the server", "So other devices can still read it", form.leaveOnServer) { v ->
                        viewModel.edit { it.copy(leaveOnServer = v) }
                    }
                    if (form.leaveOnServer) {
                        Field(
                            "Delete from the server after days (empty: never)", form.deleteAfterDays,
                            { v -> viewModel.edit { it.copy(deleteAfterDays = v) } },
                            KeyboardType.Number, form.daysError, "1 to 3650, or empty",
                        )
                    } else {
                        Text(
                            "Mail is removed from the server once downloaded. This phone will hold the only copy.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
                Toggle("Show in All inboxes", "", form.inAllInboxes) { v -> viewModel.edit { it.copy(inAllInboxes = v) } }
            }
        }
        if (state.editing) {
            item(key = "actions") {
                Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (onOpenFolders != null) PillButton("Open folders", onOpenFolders, Modifier.fillMaxWidth(), tone = ButtonTone.Tonal)
                    PillButton("Remove account", { removing = true }, Modifier.fillMaxWidth(), tone = ButtonTone.Tonal)
                }
            }
        }
    }
    if (removing) {
        val lost = if (viewModel.onlyCopy) {
            " This account does not leave mail on the server, so the copy on this phone may be the only one. It will be lost."
        } else {
            " Mail on the server is not changed."
        }
        AlertDialog(
            onDismissRequest = { removing = false },
            title = { Text("Remove ${form.email}?") },
            text = { Text("Its password, mail, drafts and unsent messages are removed from this phone.$lost") },
            confirmButton = {
                TextButton(onClick = { removing = false; viewModel.remove() }) { Text("Remove") }
            },
            dismissButton = { TextButton(onClick = { removing = false }) { Text("Cancel") } },
        )
    }
}

/** Keeps the screen out of screenshots and the recents picture while a password can be on it. */
@Composable
private fun NoScreenshots() {
    val window = LocalActivity.current?.window ?: return
    DisposableEffect(window) {
        window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        onDispose { window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE) }
    }
}

@Composable
private fun FormCard(content: @Composable ColumnScope.() -> Unit) {
    AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp), content = content)
    }
}

@Composable
private fun Toggle(title: String, note: String, value: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(value = value, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
            if (note.isNotEmpty()) Text(note, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Switch(checked = value, onCheckedChange = null)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SecurityChoice(label: String, selected: Security, onSelect: (Security) -> Unit) {
    Column {
        Text(label, Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Security.entries.forEach { PillChip(it.label, selected == it, { onSelect(it) }) }
        }
    }
}

@Composable
private fun PasswordField(state: TextFieldState, label: String, hint: String, isError: Boolean) {
    val scheme = MaterialTheme.colorScheme
    var focused by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Text(label, Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.Medium), color = scheme.onSurfaceVariant)
        BasicSecureTextField(
            state = state,
            textStyle = MaterialTheme.typography.titleSmall.copy(color = scheme.onSurface),
            cursorBrush = SolidColor(scheme.primary),
            textObfuscationMode = TextObfuscationMode.Hidden,
            modifier = Modifier
                .fillMaxWidth()
                .onFocusChanged { focused = it.isFocused }
                .semantics {
                    contentDescription = label
                    contentType = ContentType.Password
                    if (isError) error("Enter the password")
                },
            decorator = { inner ->
                Box(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 50.dp)
                        .background(scheme.background, FieldShape)
                        .border(fieldBorder(focused, isError), FieldShape)
                        .padding(horizontal = 14.dp, vertical = 8.dp),
                    contentAlignment = Alignment.CenterStart,
                ) { inner() }
            },
        )
        if (isError) Text("Enter the password", Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelMedium, color = scheme.error)
        if (hint.isNotEmpty()) Text(hint, Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant)
    }
}

@Composable
private fun Segments(selected: AccountKind, onSelect: (AccountKind) -> Unit) {
    val x = AppTheme.extended
    Row(
        Modifier
            .padding(start = 16.dp, end = 16.dp, top = 6.dp)
            .fillMaxWidth()
            .background(x.bar, CircleShape)
            .padding(6.dp)
            .selectableGroup(),
    ) {
        listOf(AccountKind.IMAP to "Synced everywhere", AccountKind.POP3 to "Kept on this device").forEach { (kind, note) ->
            val on = kind == selected
            Column(
                Modifier
                    .weight(1f)
                    .heightIn(min = 64.dp)
                    .background(if (on) x.selected else Color.Transparent, CircleShape)
                    .selectable(selected = on, onClick = { onSelect(kind) }, role = Role.Tab)
                    .padding(8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                val main = if (on) x.onSelected else MaterialTheme.colorScheme.onSurface
                val sub = if (on) x.onSelected else MaterialTheme.colorScheme.onSurfaceVariant
                Text(kind.label, style = MaterialTheme.typography.titleMedium, color = main, textAlign = TextAlign.Center)
                Text(note, style = MaterialTheme.typography.bodySmall.copy(fontSize = MaterialTheme.typography.labelMedium.fontSize), color = sub, textAlign = TextAlign.Center)
            }
        }
    }
}

@Composable
private fun Field(
    label: String,
    value: String,
    onValue: (String) -> Unit,
    keyboard: KeyboardType,
    isError: Boolean,
    errorText: String,
    modifier: Modifier = Modifier.fillMaxWidth(),
    enabled: Boolean = true,
    onLeave: () -> Unit = {},
) {
    val scheme = MaterialTheme.colorScheme
    var focused by remember { mutableStateOf(false) }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Text(label, Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.Medium), color = scheme.onSurfaceVariant)
        BasicTextField(
            value = value,
            onValueChange = onValue,
            enabled = enabled,
            singleLine = true,
            textStyle = MaterialTheme.typography.titleSmall.copy(
                fontWeight = FontWeight.Medium,
                color = if (enabled) scheme.onSurface else scheme.onSurfaceVariant,
            ),
            cursorBrush = SolidColor(scheme.primary),
            keyboardOptions = KeyboardOptions(keyboardType = keyboard, autoCorrectEnabled = false),
            modifier = Modifier
                .fillMaxWidth()
                .onFocusChanged {
                    if (focused && !it.isFocused) onLeave()
                    focused = it.isFocused
                }
                .semantics {
                    contentDescription = label
                    if (isError) error(errorText)
                },
            decorationBox = { inner ->
                Box(
                    Modifier
                        .fillMaxWidth()
                        .heightIn(min = 50.dp)
                        .background(scheme.background, FieldShape)
                        .border(fieldBorder(focused, isError), FieldShape)
                        .padding(horizontal = 14.dp, vertical = 8.dp),
                    contentAlignment = Alignment.CenterStart,
                ) { inner() }
            },
        )
        if (isError) {
            Text(errorText, Modifier.padding(start = 4.dp), style = MaterialTheme.typography.labelMedium, color = scheme.error)
        }
    }
}
