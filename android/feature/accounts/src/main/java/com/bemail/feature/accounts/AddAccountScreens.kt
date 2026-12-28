package com.bemail.feature.accounts

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.bemail.core.designsystem.R
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.ButtonTone
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.NoteLine
import com.bemail.core.designsystem.component.PillButton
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
fun AddProviderScreen(onBack: () -> Unit, onSignIn: (AccountKind) -> Unit, onOther: (AccountKind) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    SetupScreen(
        "Add account",
        "Choose where your mail is. This version shows demo mail only; connecting a real mailbox arrives in the next version.",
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
            SectionLabel("Sign in with your browser")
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
        item { NoteLine(BeIcons.Lock, AppTheme.extended.success, "With Gmail and Outlook, beMAIL never sees your password.") }
    }
}

@Composable
fun SignInScreen(kind: AccountKind, onBack: () -> Unit) {
    val company = if (kind == AccountKind.GMAIL) "Google" else "Microsoft"
    val scheme = MaterialTheme.colorScheme
    SetupScreen(
        kind.label,
        "Browser sign-in arrives in the next version of beMAIL. Nothing is opened or sent from this screen.",
        onBack,
        bottomBar = {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                PillButton("Back to accounts", onBack, Modifier.weight(1f), tone = ButtonTone.Tonal)
            }
        },
    ) {
        item {
            AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp)) {
                Column(
                    Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 22.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Box(Modifier.size(92.dp), contentAlignment = Alignment.Center) {
                        Icon(LineIcons.Scallop, contentDescription = null, Modifier.fillMaxSize(), tint = scheme.primary)
                        Icon(BeIcons.Globe, contentDescription = null, Modifier.size(40.dp), tint = scheme.onPrimary)
                    }
                    Text(
                        "Coming in the next version",
                        Modifier.semantics { heading() },
                        style = MaterialTheme.typography.headlineSmall.copy(fontSize = MaterialTheme.typography.headlineSmall.fontSize * 0.92f),
                        color = scheme.onSurface,
                        textAlign = TextAlign.Center,
                    )
                    Text(
                        "This version cannot sign in to $company yet, so no browser opens and no account is added. " +
                            "When it can, you will sign in on $company’s own page and come straight back here.",
                        style = MaterialTheme.typography.bodyLarge.copy(fontSize = MaterialTheme.typography.titleSmall.fontSize),
                        color = scheme.onSurfaceVariant,
                        textAlign = TextAlign.Center,
                    )
                }
            }
        }
        item {
            SectionLabel("What beMAIL will ask for")
            AppCard(Modifier.padding(horizontal = 16.dp)) {
                CardRow("Read and organise mail", "So your folders stay in sync", leading = { TintedIcon(BeIcons.Inbox, scheme.primary) })
                RowDivider()
                CardRow("Send mail as you", "Only when you press Send", leading = { TintedIcon(BeIcons.Send, scheme.primary) })
                RowDivider()
                CardRow("See your email address", "To name the account", leading = { TintedIcon(BeIcons.Accounts, scheme.primary) })
            }
        }
        item {
            NoteLine(BeIcons.Lock, AppTheme.extended.success, "Your password stays with $company. You can remove access there at any time.")
        }
    }
}

@Composable
fun AddAccountScreen(initial: AccountKind, onBack: () -> Unit) {
    // Server names and the address only; a password is never asked for in this version.
    var form by remember { mutableStateOf(AccountForm().withProtocol(initial)) }
    var notice by rememberSaveable { mutableStateOf(false) }
    SetupScreen(
        "Other account",
        "Your provider lists its server names, ports and encryption in its help pages.",
        onBack,
        bottomBar = {
            PillButton(
                "Test and connect",
                {
                    form = form.copy(submitted = true)
                    if (form.isValid) notice = true
                },
                Modifier.fillMaxWidth(),
                icon = BeIcons.Check,
            )
        },
    ) {
        item { Segments(form.protocol) { form = form.withProtocol(it) } }
        item {
            AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 14.dp)) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Field("Email address", form.email, { form = form.withEmail(it) }, KeyboardType.Email, form.emailError, "Enter a full address")
                    Field("Password", "Not asked for in this version", {}, KeyboardType.Text, false, "", enabled = false)
                    form.suggestionDomain?.let { domain ->
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            Icon(LineIcons.Check, contentDescription = null, Modifier.size(20.dp), tint = AppTheme.extended.success)
                            Text(
                                "Suggested server names for $domain. Check them with your provider.",
                                style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.Medium),
                                color = AppTheme.extended.success,
                            )
                        }
                    }
                }
            }
        }
        item {
            AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp)) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Field(
                            "Incoming (${form.protocol.label})", form.incomingHost, { form = form.withServers(incomingHost = it) },
                            KeyboardType.Uri, form.incomingHostError, "Enter a server name", Modifier.weight(1f),
                        )
                        Field(
                            "Port", form.incomingPort, { form = form.copy(incomingPort = it) },
                            KeyboardType.Number, form.incomingPortError, "1 to 65535", Modifier.width(92.dp),
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Field(
                            "Outgoing (SMTP)", form.outgoingHost, { form = form.withServers(outgoingHost = it) },
                            KeyboardType.Uri, form.outgoingHostError, "Enter a server name", Modifier.weight(1f),
                        )
                        Field(
                            "Port", form.outgoingPort, { form = form.copy(outgoingPort = it) },
                            KeyboardType.Number, form.outgoingPortError, "1 to 65535", Modifier.width(92.dp),
                        )
                    }
                    Row(
                        Modifier.semantics(mergeDescendants = true) {},
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        TintedIcon(BeIcons.Lock, MaterialTheme.colorScheme.primary)
                        Column {
                            Text("Encryption", style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
                            Text("SSL/TLS on both servers", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }
    }
    if (notice) {
        Notice(
            "Not connected yet",
            "Connecting to real mail arrives in the next version. Nothing was sent or saved.",
        ) { notice = false }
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
                .onFocusChanged { focused = it.isFocused }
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
