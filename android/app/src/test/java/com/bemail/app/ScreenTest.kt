package com.bemail.app

import android.app.Application
import android.os.Looper
import android.view.accessibility.AccessibilityManager
import androidx.activity.ComponentActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotDisplayed
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.test.swipeUp
import androidx.compose.ui.unit.Density
import androidx.navigation3.runtime.NavKey
import com.bemail.app.update.UpdateState
import com.bemail.app.update.Updates
import com.bemail.core.data.AccountManager
import com.bemail.core.data.AttachmentStaging
import com.bemail.core.data.MailRepository
import com.bemail.core.testing.SampleMailRepository
import com.bemail.core.testing.InMemoryDraftRepository
import com.bemail.core.testing.InMemorySettingsRepository
import com.bemail.core.testing.SampleCalendarRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.AddStage
import com.bemail.core.model.Address
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.Draft
import com.bemail.core.model.DraftAttachment
import com.bemail.core.model.Quote
import com.bemail.core.model.Security
import com.bemail.core.model.ServerSetup
import com.bemail.core.model.Settings
import com.bemail.core.model.Transfer
import com.bemail.core.model.TransferCode
import com.bemail.feature.message.RenderedMail
import com.github.takahirom.roborazzi.captureRoboImage
import java.io.File
import java.time.Clock
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Behaviour on the real screens, and the pictures CI publishes to the ci-screenshots branch. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
// A plain Application: the real one opens the mail engine, which only exists as an Android library.
@Config(sdk = [35], qualifiers = "w411dp-h891dp-420dpi", application = Application::class)
class ScreenTest {
    @get:Rule
    val compose = createAndroidComposeRule<ComponentActivity>()

    private val updates = FakeUpdates()

    private fun env(mail: (MailRepository) -> MailRepository = { it }): AppEnv {
        // A Monday evening, which gives the times and weekdays of the design.
        val clock = Clock.fixed(Instant.parse("2026-03-09T18:03:00Z"), ZoneOffset.UTC)
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Unconfined)
        val drafts = InMemoryDraftRepository()
        runBlocking {
            drafts.save(
                Draft(
                    id = "reply-m1",
                    accountId = "personal",
                    to = listOf("achieng.otieno@example.com"),
                    subject = "Re: Venue photos for Saturday",
                    body = "Hi Achieng,\n\nThese are lovely. Garden for the tables, terrace for music. We are 46 people " +
                        "as of today.\n\nI will send the final list on Wednesday morning.",
                    quote = Quote("Achieng", "17:42", "Here are the shots from this morning. The garden side gets the best light after four."),
                ),
            )
        }
        return AppEnv(
            mail(SampleMailRepository(clock, scope, drafts)), drafts, InMemorySettingsRepository(), clock, Messenger(), scope, NoFiles, NoAccounts,
            attachments = null,
            renderer = { html, _, _ -> RenderedMail(html, false) },
            updates = updates,
            calendar = SampleCalendarRepository(LocalDate.of(2026, 3, 9), ZoneOffset.UTC),
            zone = MutableStateFlow(ZoneOffset.UTC),
        )
    }

    private fun show(
        vararg stack: NavKey,
        dark: Boolean = true,
        fontScale: Float = 1f,
        env: AppEnv = env(),
        welcome: Boolean = false,
    ) {
        compose.setContent {
            val density = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(density.density, fontScale)) {
                AppTheme(darkTheme = dark) { BeMailRoot(env, stack.toList(), welcome, secureForms = false) }
            }
        }
        compose.waitForIdle()
    }

    private fun picture(name: String) {
        compose.waitForIdle()
        compose.onRoot().captureRoboImage("build/screenshots/$name.png")
    }

    private fun scrollDown() {
        compose.onNodeWithTag("mailList").performTouchInput { swipeUp(startY = height * 0.8f, endY = height * 0.45f) }
        compose.waitForIdle()
    }

    @Test
    fun inboxDark() {
        show(InboxKey)
        compose.onNodeWithText("4 accounts · 2 unread").assertIsDisplayed()
        picture("inbox_dark")
    }

    @Test
    fun inboxLight() {
        show(InboxKey, dark = false)
        picture("inbox_light")
    }

    @Test
    fun headerHidesOnScrollDownAndReturnsOnScrollUp() {
        show(InboxKey)
        scrollDown()
        compose.onNodeWithText("All inboxes").assertIsNotDisplayed()
        picture("inbox_scrolled")
        compose.onNodeWithTag("mailList").performTouchInput { swipeDown(startY = height * 0.4f, endY = height * 0.55f) }
        compose.waitForIdle()
        compose.onNodeWithText("All inboxes").assertIsDisplayed()
    }

    @Test
    fun headerStaysWhileTouchExplorationIsOn() {
        val manager = compose.activity.getSystemService(AccessibilityManager::class.java)
        shadowOf(manager).setTouchExplorationEnabled(true)
        show(InboxKey)
        scrollDown()
        compose.onNodeWithText("All inboxes").assertIsDisplayed()
    }

    /** A check that ends before the screen has drawn it must not leave the indicator behind. */
    @Test
    fun pullingToRefreshLetsGoOfTheIndicator() {
        var checks = 0
        val quick = env { sample ->
            object : MailRepository by sample {
                override suspend fun refresh(): String? {
                    checks++
                    return null
                }
            }
        }
        show(InboxKey, env = quick)
        repeat(2) { pull ->
            compose.onNodeWithTag("mailList").performTouchInput { swipeDown() }
            compose.waitForIdle()
            assertEquals(pull + 1, checks)
            compose.waitUntil(5_000) {
                // The shortest time the indicator stays is counted on the main looper.
                shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(100))
                compose.onAllNodesWithTag("refreshIndicator").fetchSemanticsNodes().isEmpty()
            }
        }
    }

    @Test
    fun tappingAMessageOpensIt() {
        show(InboxKey)
        compose.onNodeWithText("Budget review moved to Thursday").performClick()
        compose.waitForIdle()
        compose.onNodeWithContentDescription("More actions").assertIsDisplayed()
        compose.onNodeWithText("Work · Inbox").assertIsDisplayed()
    }

    @Test
    fun message() {
        show(InboxKey, MessageKey("m1"))
        picture("message_dark")
    }

    @Test
    fun theSenderShowsWhoElseGotIt() {
        show(InboxKey, MessageKey("m1"))
        val address = "leila.hassan@example.com"
        compose.onNodeWithText(address).assertDoesNotExist()
        compose.onNode(hasClickAction() and hasText("to you and 2 others", substring = true)).performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Cc").assertIsDisplayed()
        compose.onNodeWithText(address).assertIsDisplayed()
        picture("message_people_dark")
    }

    @Test
    fun aReplyGoesToEveryone() {
        show(InboxKey, MessageKey("m1"))
        compose.onNodeWithText("Reply all").performClick()
        compose.waitForIdle()
        compose.onAllNodesWithText("Leila Hassan", substring = true).onFirst().assertExists()
        picture("reply_all_dark")
    }

    @Test
    fun theQuotedEmailOpensAndLinesAreNumbered() {
        show(InboxKey, MessageKey("m1"), ComposeKey(ComposeMode.REPLY_ALL, "m1"))
        compose.onNodeWithContentDescription("Numbered list").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Achieng Otieno, ", substring = true).performClick()
        compose.waitForIdle()
        compose.onNodeWithText("Can you confirm the headcount by Wednesday?", substring = true).assertIsDisplayed()
        picture("compose_quote_open_dark")
    }

    @Test
    fun htmlMessage() {
        show(InboxKey, MessageKey("m6"), dark = false)
        picture("message_html_light")
    }

    @Test
    fun reply() {
        show(InboxKey, MessageKey("m1"), ComposeKey(ComposeMode.REPLY, "m1"))
        compose.onNodeWithText("Draft saved").assertIsDisplayed()
        picture("compose_dark")
    }

    @Test
    fun accountsAreFirstOnMore() {
        show(InboxKey, MoreKey)
        compose.onNodeWithText("personal@example.com").assertIsDisplayed()
        compose.onNodeWithText("Add account").assertIsDisplayed()
        picture("more_dark")
    }

    @Test
    fun calendarTab() {
        show(InboxKey)
        compose.onNodeWithContentDescription("Calendar").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("March 2026").assertIsDisplayed()
    }

    /** Between tabs one bar stays in place; to other pages each tab has its own. There must be one to press at every step. */
    @Test
    fun oneBarBetweenTabsAndPages() {
        show(InboxKey)
        val aTab = SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Tab)
        fun tab(name: String) {
            compose.onNode(aTab and hasContentDescription(name)).performClick()
            compose.waitForIdle()
        }
        tab("Starred")
        tab("Calendar")
        compose.onNodeWithText("March 2026").assertIsDisplayed()
        tab("Inbox")
        compose.onNodeWithText("All inboxes").assertIsDisplayed()
        compose.onNodeWithText("Budget review moved to Thursday").performClick()
        compose.waitForIdle()
        compose.onNode(aTab).assertDoesNotExist()
        compose.onNodeWithContentDescription("Back").performClick()
        compose.waitForIdle()
        tab("Calendar")
        compose.onNodeWithText("March 2026").assertIsDisplayed()
    }

    /** Someone to suggest: the sample mail has nobody whose address begins like these. */
    private fun withBrians() = env { sample ->
        val people = listOf(
            Address("Brian Kariuki", "briankariu@gmail.com"),
            Address("Brian Kariuki", "brian.kariuki@icta.go.ke"),
            Address("Brenda Njeri", "brenda@example.org"),
        )
        object : MailRepository by sample {
            override suspend fun suggest(prefix: String) = people.filter { it.email.startsWith(prefix) }
            override fun contact(email: String) = people.firstOrNull { it.email == email } ?: sample.contact(email)
        }
    }

    private fun typeRecipient(text: String) {
        compose.onNodeWithContentDescription("To recipients").performTextInput(text)
        compose.waitUntil(5_000) {
            // The pause before looking up is counted on the main looper.
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(100))
            compose.onAllNodesWithTag("suggestions").fetchSemanticsNodes().isNotEmpty()
        }
    }

    @Test
    fun recipientsAreSuggested() {
        show(InboxKey, ComposeKey(ComposeMode.NEW), env = withBrians())
        typeRecipient("br")
        compose.onNodeWithText("brenda@example.org").assertIsDisplayed()
        picture("suggest_dark")
        compose.onNodeWithText("brian.kariuki@icta.go.ke").performClick()
        compose.waitForIdle()
        compose.onNodeWithTag("suggestions").assertDoesNotExist()
        compose.onNodeWithText("Brian Kariuki").assertIsDisplayed()
        compose.onNodeWithContentDescription("To recipients").assertIsFocused()
    }

    @Test
    fun recipientSuggestionsLight() {
        show(InboxKey, ComposeKey(ComposeMode.NEW), dark = false, env = withBrians())
        typeRecipient("br")
        picture("suggest_light")
    }

    @Test
    @Config(qualifiers = "w360dp-h780dp-420dpi")
    fun recipientSuggestionsNarrowWithLargeText() {
        show(InboxKey, ComposeKey(ComposeMode.NEW), fontScale = 1.3f, env = withBrians())
        typeRecipient("br")
        picture("suggest_360_font130")
    }

    @Test
    fun addProvider() {
        show(InboxKey, MoreKey, AddProviderKey)
        picture("add_provider_dark")
    }

    @Test
    fun addAccount() {
        show(InboxKey, AddAccountKey(AccountKind.IMAP))
        compose.onNodeWithContentDescription("Email address").performTextInput("hello@example.org")
        picture("add_account_dark")
    }

    @Test
    fun welcome() {
        show(InboxKey, welcome = true)
        compose.onNodeWithText("Add account").assertIsDisplayed()
        picture("welcome_dark")
    }

    @Test
    fun gmailAppPassword() {
        show(InboxKey, SignInKey(AccountKind.GMAIL))
        compose.onNodeWithText("Use an app password").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("imap.gmail.com").assertIsDisplayed()
        picture("add_gmail_dark")
    }

    @Test
    fun outlook() {
        show(InboxKey, SignInKey(AccountKind.OUTLOOK))
        picture("outlook_dark")
    }

    @Test
    fun shareCode() {
        show(InboxKey, MoreKey, ShareKey)
        compose.onNodeWithContentDescription("Code with your account settings").assertIsDisplayed()
        picture("share_dark")
    }

    @Test
    fun importedAccountsOpenAFilledInForm() {
        val own = sample("1").copy(email = "hello@example.org")
        val code = TransferCode.encode(Transfer(listOf(own, sample("2")), Settings()))
        show(InboxKey, ImportKey(code), dark = false)
        compose.onNodeWithText("1 to add").assertIsDisplayed()
        picture("import_light")
        compose.onNodeWithText("Account 2").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("mail2.example.org").assertIsDisplayed()
        picture("import_form_light")
    }

    @Test
    fun scanWithoutACamera() {
        show(InboxKey, ScanKey)
        compose.onNodeWithText("The camera cannot be used").assertIsDisplayed()
    }

    @Test
    fun anUpdateIsOfferedAboveTheMail() {
        updates.state.value = UpdateState.Ready("9.9.9")
        show(InboxKey)
        compose.onNodeWithText("beMAIL 9.9.9 is ready").assertIsDisplayed()
        picture("update_dark")
        compose.onNodeWithText("beMAIL 9.9.9 is ready").performClick()
        assertEquals(1, updates.advanced)
        // One that downloads by itself is not mentioned.
        updates.state.value = UpdateState.Downloading("9.9.9", 40, asked = false)
        compose.waitForIdle()
        compose.onNodeWithText("Downloading beMAIL 9.9.9").assertDoesNotExist()
    }

    @Test
    fun tappingTheVersionLooksForAnUpdate() {
        show(InboxKey, MoreKey, dark = false)
        compose.onNodeWithTag("moreList").performScrollToNode(hasText("beMAIL ${BuildConfig.VERSION_NAME}"))
        compose.onNodeWithText("beMAIL ${BuildConfig.VERSION_NAME}").performClick()
        assertEquals(1, updates.advanced)
        compose.onNodeWithText("About", ignoreCase = true).assertDoesNotExist()
    }

    @Test
    fun signIn() {
        show(InboxKey, SignInKey(AccountKind.GMAIL))
        picture("signin_dark")
    }

    @Test
    fun folders() {
        show(InboxKey, FoldersKey)
        picture("folders_dark")
    }

    @Test
    fun more() {
        show(InboxKey, MoreKey, dark = false)
        picture("more_light")
    }

    @Test
    @Config(qualifiers = "w360dp-h780dp-420dpi")
    fun inboxNarrowWithLargeText() {
        show(InboxKey, fontScale = 1.3f)
        picture("inbox_360_font130")
    }

    @Test
    @Config(qualifiers = "w360dp-h780dp-420dpi")
    fun replyNarrowWithLargeText() {
        show(InboxKey, ComposeKey(ComposeMode.REPLY, "m1"), fontScale = 1.3f)
        picture("compose_360_font130")
    }

    @Test
    @Config(qualifiers = "w1000dp-h700dp-240dpi")
    fun wideWindow() {
        show(InboxKey)
        compose.onNodeWithText("Budget review moved to Thursday").performClick()
        picture("inbox_tablet")
    }
}

internal class FakeUpdates : Updates {
    override val state = MutableStateFlow<UpdateState>(UpdateState.None())
    var advanced = 0
    override fun advance() {
        advanced++
    }
}

internal object NoFiles : AttachmentStaging {
    override suspend fun stage(uri: String): DraftAttachment = DraftAttachment(uri, 0, uri)
    override fun newFile(name: String) = File(name)
    override suspend fun clean(keep: Set<String>) {}
}

private fun sample(id: String) = AccountSetup(
    email = "person$id@example.org",
    kind = AccountKind.IMAP,
    incoming = ServerSetup("mail$id.example.org", 993, Security.TLS),
    outgoing = ServerSetup("smtp$id.example.org", 587, Security.STARTTLS),
    name = "Account $id",
)

internal object NoAccounts : AccountManager {
    override suspend fun discover(email: String): AccountSetup? = null
    override suspend fun add(setup: AccountSetup, password: ByteArray, progress: (AddStage) -> Unit) = "1"
    override suspend fun setup(id: String): AccountSetup? = sample(id)
    override suspend fun update(id: String, setup: AccountSetup, password: ByteArray?) {}
    override suspend fun remove(id: String) {}
    override suspend fun storageBytes() = 0L
}
