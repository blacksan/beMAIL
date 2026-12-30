package com.bemail.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS
import android.provider.Settings.EXTRA_APP_PACKAGE
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.core.content.edit
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.model.MailFailure
import com.bemail.core.model.Settings
import com.bemail.core.model.ThemeMode
import java.time.LocalDate
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private val container get() = (application as BeMailApplication).container

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // A recreated activity still has its first intent: it was dealt with then.
        if (savedInstanceState == null) handle(intent)
        val container = container
        setContent {
            val stored: Settings? by container.settings.settings.collectAsStateWithLifecycle(initialValue = null)
            // Nothing until the theme choice is read, so the wrong theme never flashes.
            val settings = stored ?: return@setContent
            val dark = when (settings.themeMode) {
                ThemeMode.SYSTEM -> isSystemInDarkTheme()
                ThemeMode.LIGHT -> false
                ThemeMode.DARK -> true
            }
            LaunchedEffect(dark) {
                val bars = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { dark }
                enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
            }
            AppTheme(darkTheme = dark, dynamicColor = settings.wallpaperColors) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
                    Mail(container)
                }
            }
        }
    }

    @Composable
    private fun Mail(container: AppContainer) {
        // Opened here first, so that a phone whose mail store cannot be read says so instead of looking empty.
        val problem by produceState<String?>(initialValue = null) {
            value = try {
                container.engine.call { accounts().size }
                ""
            } catch (e: MailFailure) {
                e.message
            }
        }
        when (val failure = problem) {
            null -> Unit
            "" -> {
                val env = container.real
                val accounts by env.mail.observeAccounts().collectAsStateWithLifecycle(initialValue = null)
                val count = accounts?.size ?: return
                if (count > 0) AskForNotifications()
                Root(env, welcome = count == 0)
            }
            else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                EmptyState(BeIcons.About, "beMAIL could not open its mail", failure)
            }
        }
    }

    @Composable
    private fun Root(env: AppEnv, welcome: Boolean) {
        val requests = remember { container.requests.receiveAsFlow() }
        BeMailRoot(
            env,
            welcome = welcome,
            requests = requests,
            onNotificationSettings = {
                startActivity(Intent(ACTION_APP_NOTIFICATION_SETTINGS).putExtra(EXTRA_APP_PACKAGE, packageName))
            },
        )
    }

    /** Asked once, when there is first an account whose mail could be announced. */
    @Composable
    private fun AskForNotifications() {
        if (Build.VERSION.SDK_INT < 33) return
        val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
        LaunchedEffect(Unit) {
            val asked = getSharedPreferences("asked", MODE_PRIVATE)
            if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED &&
                !asked.getBoolean("notifications", false)
            ) {
                asked.edit { putBoolean("notifications", true) }
                launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    private fun handle(intent: Intent) {
        if (intent.action == ACTION_OPEN_MESSAGE) {
            intent.getStringExtra(EXTRA_MESSAGE_ID)?.let { container.requests.trySend(MessageKey(it)) }
            return
        }
        if (intent.action == ACTION_OPEN_EVENT) {
            val event = intent.getLongExtra(EXTRA_EVENT_ID, -1)
            if (event >= 0) container.requests.trySend(EventKey(event, intent.getLongExtra(EXTRA_OCCURRENCE, 0)))
            return
        }
        if (intent.action == ACTION_OPEN_CALENDAR) {
            container.requests.trySend(CalendarKey)
            return
        }
        if (intent.action == ACTION_NEW_EVENT) {
            container.requests.trySend(EditEventKey(day = LocalDate.now().toString()))
            return
        }
        val request = composeRequest(intent) ?: return
        lifecycleScope.launch { draftFrom(container, request) }
    }
}
