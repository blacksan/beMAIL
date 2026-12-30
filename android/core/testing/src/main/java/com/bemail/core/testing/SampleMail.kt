package com.bemail.core.testing

import com.bemail.core.model.Account
import com.bemail.core.model.AccountKind
import com.bemail.core.model.Address
import com.bemail.core.model.Attachment
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MessageSummary
import java.time.Duration
import java.time.Instant

/** Entirely fictional mail on example.com, example.org and example.net. */
internal object SampleMail {
    val accounts = listOf(
        Account("personal", "Personal", "personal@example.com", AccountKind.GMAIL),
        Account("work", "Work", "work@example.com", AccountKind.OUTLOOK),
        Account("studio", "Studio", "hello@example.org", AccountKind.IMAP),
        Account("old", "Old mailbox", "old@example.net", AccountKind.POP3),
    )

    fun folderId(accountId: String, role: FolderRole) = "$accountId/${role.name.lowercase()}"

    val folders: List<Folder> = accounts.flatMap { a ->
        val roles = buildList {
            add(FolderRole.INBOX to "Inbox")
            add(FolderRole.SENT to "Sent")
            add(FolderRole.ARCHIVE to "Archive")
            if (a.kind != AccountKind.POP3) add(FolderRole.SPAM to "Spam")
            add(FolderRole.TRASH to "Trash")
        }
        roles.map { (role, name) -> Folder(folderId(a.id, role), a.id, name, role) }
    } + Folder("work/contracts", "work", "Contracts", FolderRole.CUSTOM)

    private fun person(name: String, color: Long) =
        Address(name, name.lowercase().replace("á", "a").replace(' ', '.') + "@example.com", color)

    private val achieng = person("Achieng Otieno", 0xFF5B3FA8)
    private val daniel = person("Daniel Mwangi", 0xFF14606B)
    private val harbour = person("Harbour Books", 0xFF8A2D3B)
    private val leila = person("Leila Hassan", 0xFF3E5A2A)
    private val tomas = person("Tomás Rivera", 0xFF2B3A67)
    private val northline = person("Northline Rail", 0xFF4A2E1F)
    private val wanjiru = person("Wanjiru Kamau", 0xFF5C2450)
    private val printRoom = person("Print Room", 0xFF1F3B57)
    private val samuel = person("Samuel Kiprono", 0xFF14606B)
    private val garden = person("Garden Club", 0xFF3E5A2A)
    private val ines = person("Ines Duarte", 0xFF5B3FA8)
    private val library = person("City Library", 0xFF1F3B57)
    private val peter = person("Peter Njoroge", 0xFF8A2D3B)
    private val studioNine = person("Studio Nine", 0xFF4A2E1F)
    private val people = listOf(
        achieng, daniel, harbour, leila, tomas, northline, wanjiru, printRoom, samuel, garden, ines, library, peter, studioNine,
    )

    private fun me(accountId: String): Address {
        val a = accounts.first { it.id == accountId }
        return Address("You", a.email)
    }

    private fun message(
        id: String,
        account: String,
        from: Address,
        subject: String,
        preview: String,
        sentAt: Instant,
        unread: Boolean = false,
        starred: Boolean = false,
        attachments: List<Attachment> = emptyList(),
        body: String = "Hi,\n\n$preview\n\n${from.name.substringBefore(' ')}",
        html: String? = null,
        folder: String = folderId(account, FolderRole.INBOX),
        conversation: String = id,
        others: List<Address> = emptyList(),
        cc: List<Address> = emptyList(),
    ) = MailMessage(
        summary = MessageSummary(
            id = id, accountId = account, folderId = folder, conversationId = conversation, from = from, subject = subject,
            preview = preview, sentAt = sentAt, unread = unread, starred = starred, hasAttachments = attachments.isNotEmpty(),
        ),
        to = listOf(me(account)) + others,
        cc = cc,
        bodyText = body,
        bodyHtml = html,
        attachments = attachments,
    )

    private fun file(id: String, name: String, kb: Long, type: String = "application/pdf") =
        Attachment(id, name, kb * 1000, type)

    private val receiptHtml = """
        <h2>Receipt for trip 4471</h2>
        <p>Thank you for travelling with us. Your receipt is attached.</p>
        <table style="width:100%;border-collapse:collapse">
          <tr><td>Riverside to Old Town, single</td><td style="text-align:right">14.00</td></tr>
          <tr><td>Seat reservation</td><td style="text-align:right">2.00</td></tr>
          <tr><td><b>Total</b></td><td style="text-align:right"><b>16.00</b></td></tr>
        </table>
        <p>Timetables are on <a href="https://example.com/timetable">example.com/timetable</a>.</p>
        <p><small>This is a test message. No images or scripts are loaded.</small></p>
    """.trimIndent()

    /** [now] anchors the list: with 18:03 the times are those of the design. */
    fun messages(now: Instant): List<MailMessage> {
        fun ago(minutes: Long) = now.minus(Duration.ofMinutes(minutes))
        fun days(n: Long, minutes: Long = 0) = now.minus(Duration.ofDays(n)).minus(Duration.ofMinutes(minutes))

        val venue = listOf(
            message(
                "m1", "personal", achieng, "Venue photos for Saturday",
                "Here are the shots from this morning. The garden side gets the best light after four.", ago(21),
                unread = true,
                attachments = listOf(
                    file("a1", "Garden at sunset.jpg", 1900, "image/jpeg"),
                    file("a2", "Lakeside lawn.jpg", 1900, "image/jpeg"),
                    file("a3", "Terrace in the evening.jpg", 1800, "image/jpeg"),
                    file("a4", "Floor plan.pdf", 1200),
                ),
                body = "Hi,\n\nHere are the shots from this morning. The garden side gets the best light after four, so I " +
                    "would set the tables there and keep the terrace for music.\n\nThe floor plan is attached too. Can " +
                    "you confirm the headcount by Wednesday?\n\nAchieng",
                conversation = "venue", others = listOf(wanjiru), cc = listOf(leila),
            ),
        )
        val earlierInVenue = listOf(
            Triple(leila, "I can bring the speakers", "Two of them, and the long cable.") to 1L,
            Triple(wanjiru, "Saturday works for everyone", "Shall we say doors at three?") to 2L,
            Triple(achieng, "Finding a venue", "I have two places in mind, both close by.") to 3L,
        ).mapIndexed { i, (m, d) ->
            message(
                "v$i", "personal", m.first, m.second, m.third, days(d, 60), conversation = "venue",
                folder = folderId("personal", FolderRole.ARCHIVE),
            )
        }
        val rest = listOf(
            message("m2", "work", daniel, "Budget review moved to Thursday", "Same room, 10:00. Please bring the revised figures for the second quarter.", ago(103), unread = true),
            message("m3", "personal", harbour, "Your order is ready to collect", "We are holding it at the front desk until Friday evening.", ago(238)),
            message("m4", "work", leila, "Re: Draft contract, section 4", "Marked up the two clauses we talked about. The rest reads well to me.", ago(385), starred = true, attachments = listOf(file("a5", "Contract draft.pdf", 340))),
            message("m5", "work", tomas, "Translations for the spring guide", "Spanish and Portuguese are done. French will follow on Wednesday.", days(1, 30), attachments = listOf(file("a6", "Spring guide.pdf", 820))),
            message("m6", "old", northline, "Receipt for trip 4471", "Thank you for travelling with us. Your receipt is attached.", days(1, 90), attachments = listOf(file("a7", "Receipt 4471.pdf", 96)), html = receiptHtml),
            message("m7", "personal", wanjiru, "Choir rehearsal times", "We start half an hour earlier this week, so 17:30 at the hall.", days(2, 10), starred = true),
            message("m8", "work", printRoom, "Proofs are ready", "Two versions attached. Tell us which stock you prefer.", days(2, 50), attachments = listOf(file("a8", "Proofs.pdf", 2400))),
            message("m9", "work", samuel, "Lift maintenance on Friday", "The east lift is out from 09:00 to 13:00.", days(3, 15)),
            message("m10", "personal", garden, "Seed swap, bring a friend", "Tables open at ten. Tea and cake as usual.", days(3, 80)),
            message("m11", "studio", ines, "Notes from the workshop", "Attached, with the photos of the boards.", days(4, 25), attachments = listOf(file("a9", "Workshop notes.pdf", 610))),
            message("m12", "personal", library, "Two loans due soon", "You can renew both online until Sunday.", days(4, 70)),
            message("m13", "work", peter, "Re: Van for the weekend", "Yes, it is free. Keys are with the front desk.", days(5, 5), starred = true),
            message("m14", "studio", studioNine, "Colour samples are in", "Come by any afternoon to pick one.", days(5, 40)),
        )
        val subjects = listOf(
            "Minutes from the planning call" to "The actions are at the top. Tell me if I missed one.",
            "Invoice for last month" to "Attached for your records. Nothing to do if it is already paid.",
            "Lunch next week?" to "I am free most days after one. The new place by the park is good.",
            "Updated rota" to "Two swaps since Monday, please check your own shifts.",
            "Parcel left with reception" to "It arrived this morning and is behind the desk.",
            "Photos from the walk" to "A few turned out well. I will print the best one.",
            "Question about the booking" to "Could we move it by half an hour? Everything else stays.",
            "Newsletter: what is on this month" to "Talks, a film evening and the usual Saturday market.",
            "Re: Printer on the second floor" to "Fixed. It was the paper tray again.",
            "Draft agenda" to "Add anything you want to discuss before the end of the week.",
        )
        val generated = (0 until 200).map { i ->
            val (subject, preview) = subjects[(i * 7) % subjects.size]
            message(
                "g$i", accounts[(i * 3 + i / 5) % accounts.size].id, people[(i * 5) % people.size], subject, preview,
                days(8L + i / 3, (i % 3) * 137L), starred = i % 61 == 7,
            )
        }
        val sent = listOf(
            message("s1", "work", me("work"), "Re: Budget review moved to Thursday", "Thursday is fine. I will bring the figures.", ago(90), folder = folderId("work", FolderRole.SENT)),
            message("s2", "work", leila, "Signed contract", "The signed copy, for the file.", days(9), folder = "work/contracts", attachments = listOf(file("a10", "Signed.pdf", 410))),
        )
        return venue + earlierInVenue + rest + generated + sent
    }
}
