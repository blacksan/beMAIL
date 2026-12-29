package com.bemail.feature.transfer

import android.view.WindowManager
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.NoteLine
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.designsystem.theme.AppTheme

/** Shows this device's accounts as a QR code for another device to scan. */
@Composable
fun ShareScreen(viewModel: ShareViewModel, onBack: () -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar("Set up another device", navigation = { PillIconButton(LineIcons.Back, "Back", onBack) }) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            item(key = "code") {
                AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp)) {
                    Column(
                        Modifier.fillMaxWidth().padding(20.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(16.dp),
                    ) {
                        val code = state.code
                        if (code != null) {
                            FullBrightness()
                            QrCode(code, Modifier.widthIn(max = 420.dp).fillMaxWidth())
                        }
                        Text(
                            when {
                                state.loading -> "Making the code"
                                state.error != null -> state.error.orEmpty()
                                state.accounts.isEmpty() -> "There is no account to share yet"
                                state.tooMany -> "That is more than one code can hold. Choose fewer accounts, and then do the others."
                                code == null -> "Choose at least one account"
                                else -> "On the other device, open beMAIL, tap Add account and then Scan a code."
                            },
                            style = MaterialTheme.typography.bodyLarge,
                            color = scheme.onSurface,
                            textAlign = TextAlign.Center,
                        )
                    }
                }
            }
            item(key = "note") {
                NoteLine(
                    BeIcons.Lock, AppTheme.extended.success,
                    "Passwords are not in the code: you type each one on the other device. It does show your addresses and server names, so do not post a picture of it.",
                )
            }
            if (state.accounts.size > 1) {
                item(key = "accounts") {
                    SectionLabel("In the code")
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        state.accounts.forEachIndexed { i, account ->
                            if (i > 0) RowDivider()
                            val on = i !in state.left
                            CardRow(
                                account.label,
                                account.email,
                                Modifier.toggleable(on, role = Role.Checkbox) { viewModel.toggle(i) },
                                leading = { TintedIcon(BeIcons.Mail, scheme.primary) },
                                trailing = { Checkbox(checked = on, onCheckedChange = null) },
                            )
                        }
                    }
                }
            }
        }
    }
}

/** Always dark on white, with the white border readers need, whatever the theme. */
@Composable
private fun QrCode(text: String, modifier: Modifier = Modifier) {
    val squares = remember(text) { qrSquares(text) }
    Box(
        modifier
            .aspectRatio(1f)
            .background(Color.White, RoundedCornerShape(18.dp))
            .semantics { contentDescription = "Code with your account settings" },
    ) {
        Canvas(Modifier.fillMaxSize()) {
            // Whole pixels, so that no hairlines show between the squares.
            val cell = (size.width / (squares.width + 8)).toInt().coerceAtLeast(1).toFloat()
            val start = ((size.width - cell * squares.width) / 2).toInt().toFloat()
            for (y in 0 until squares.height) {
                var x = 0
                while (x < squares.width) {
                    if (!squares.get(x, y)) {
                        x++
                        continue
                    }
                    var end = x
                    while (end < squares.width && squares.get(end, y)) end++
                    drawRect(Color.Black, Offset(start + x * cell, start + y * cell), Size((end - x) * cell, cell))
                    x = end
                }
            }
        }
    }
}

/** A bright screen is read sooner; the user's own brightness returns with leaving. */
@Composable
private fun FullBrightness() {
    val window = LocalActivity.current?.window ?: return
    DisposableEffect(window) {
        fun set(value: Float) {
            window.attributes = window.attributes.apply { screenBrightness = value }
        }
        set(WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_FULL)
        onDispose { set(WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_NONE) }
    }
}
