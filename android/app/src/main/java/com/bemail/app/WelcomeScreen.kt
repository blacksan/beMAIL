package com.bemail.app

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.bemail.core.designsystem.R
import com.bemail.core.designsystem.component.ButtonTone
import com.bemail.core.designsystem.component.PillButton
import com.bemail.core.designsystem.icon.BeIcons

/** The first start, with no account yet. */
@Composable
fun WelcomeScreen(onAddAccount: () -> Unit, onScan: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Column(
        Modifier.fillMaxSize().systemBarsPadding().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
    ) {
        Image(painterResource(R.drawable.ic_mark), contentDescription = "beMAIL logo", Modifier.size(96.dp))
        Text(
            "Welcome to beMAIL",
            Modifier.semantics { heading() },
            style = MaterialTheme.typography.headlineMedium,
            color = scheme.onSurface,
            textAlign = TextAlign.Center,
        )
        Text(
            "Your mail goes only between this phone and your own mail servers.",
            style = MaterialTheme.typography.bodyLarge,
            color = scheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )
        PillButton("Add account", onAddAccount, Modifier.fillMaxWidth(), icon = BeIcons.Add)
        PillButton("Scan a code from another device", onScan, Modifier.fillMaxWidth(), icon = BeIcons.Qr, tone = ButtonTone.Tonal)
    }
}
