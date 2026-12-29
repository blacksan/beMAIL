package com.bemail.app.update

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ReleasesTest {
    private val downloads = "https://github.com/blacksan/beMAIL/releases/download/"
    private val sum = "a".repeat(64)

    private fun release(
        tag: String,
        name: String = "beMAIL-${tag.removePrefix("android-v")}.apk",
        url: String = "$downloads$tag/$name",
        digest: String? = "\"sha256:$sum\"",
        prerelease: Boolean = false,
        draft: Boolean = false,
        size: Long = 1000,
    ) = """{"tag_name":"$tag","draft":$draft,"prerelease":$prerelease,"assets":[
        {"name":"$name.sha256","size":80,"browser_download_url":"$url.sha256","digest":"sha256:$sum"},
        {"name":"$name","size":$size,"browser_download_url":"$url","digest":$digest}]}"""

    private fun newest(vararg releases: String) = Releases.newest(releases.joinToString(",", "[", "]"), downloads)

    @Test
    fun theHighestFullAndroidVersionWins() {
        val found = newest(
            release("desktop-v9.0.0"), release("android-v1.9.0"), release("android-v1.10.0"), release("android-v1.2.0"),
            release("android-v2.0.0-rc.1", prerelease = true), release("android-v3.0.0", draft = true),
        )
        assertEquals(Release("1.10.0", "${downloads}android-v1.10.0/beMAIL-1.10.0.apk", 1000, sum), found)
    }

    @Test
    fun whatCannotBeCheckedOrLiesElsewhereIsPassedOver() {
        assertNull(newest(release("android-v2.0.0", digest = null)))
        assertNull(newest(release("android-v2.0.0", digest = "\"md5:abc\"")))
        assertNull(newest(release("android-v2.0.0", url = "https://example.org/beMAIL-2.0.0.apk")))
        assertNull(newest(release("android-v2.0.0", name = "other.apk")))
        assertNull(newest(release("android-v2.0.0", size = 0)))
        assertNull(newest(release("android-v../../x")))
        assertNull(Releases.newest("<html>", downloads))
        assertNull(Releases.newest("{\"message\":\"rate limit\"}", downloads))
    }

    @Test
    fun versionsAreComparedByNumber() {
        assertTrue(Releases.isNewer("1.10.0", "1.9.9"))
        assertTrue(Releases.isNewer("2.0.0", "1.99.99"))
        assertFalse(Releases.isNewer("1.2.0", "1.2.0"))
        assertFalse(Releases.isNewer("1.1.9", "1.2.0"))
    }

    @Test
    fun fingerprintIsSha256() {
        val file = File.createTempFile("print", null)
        try {
            file.writeText("abc")
            assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", fingerprint(file))
        } finally {
            file.delete()
        }
    }
}
