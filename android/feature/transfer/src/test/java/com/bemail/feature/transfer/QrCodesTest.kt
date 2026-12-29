package com.bemail.feature.transfer

import com.bemail.core.model.TransferCode
import java.util.Random
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class QrCodesTest {
    private val width = 1280
    private val height = 720
    private val stride = 1344

    /** A camera's view of the code: turned, grey rather than black and white, noisy, with padding after each row. */
    private fun photo(text: String, size: Double, degrees: Double): ByteArray {
        val squares = qrSquares(text)
        val random = Random(1)
        val picture = ByteArray(stride * height)
        val turn = degrees * PI / 180
        for (y in 0 until height) for (x in 0 until width) {
            val dx = x - width / 2.0
            val dy = y - height / 2.0
            val u = ((dx * cos(turn) + dy * sin(turn)) / size + 0.5) * squares.width
            val v = ((-dx * sin(turn) + dy * cos(turn)) / size + 0.5) * squares.height
            val dark = u >= 0 && v >= 0 && u < squares.width && v < squares.height && squares.get(u.toInt(), v.toInt())
            picture[y * stride + x] = ((if (dark) 60 else 190) + random.nextInt(30) - 15).toByte()
        }
        return picture
    }

    @Test
    fun aCodeIsReadAtAnyAngle() {
        val text = "BEMAIL1:" + "aB3-_x".repeat(40)
        for (degrees in listOf(0.0, 90.0, 180.0, 270.0, 12.0)) {
            assertEquals("$degrees", text, readQr(photo(text, 480.0, degrees), stride, width, height))
        }
    }

    @Test
    fun theLongestCodeIsStillReadable() {
        val random = Random(2)
        val letters = ('a'..'z') + ('A'..'Z') + ('0'..'9')
        val text = "BEMAIL1:" + (8 until TransferCode.MAX_LENGTH).map { letters[random.nextInt(letters.size)] }.joinToString("")
        assertEquals(text, readQr(photo(text, 600.0, 3.0), stride, width, height))
    }

    @Test
    fun aPictureWithoutACodeGivesNothing() {
        assertNull(readQr(ByteArray(stride * height) { 100 }, stride, width, height))
    }
}
