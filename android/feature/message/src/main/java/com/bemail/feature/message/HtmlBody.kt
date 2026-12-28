package com.bemail.feature.message

import android.content.Intent
import android.graphics.Color
import android.view.ViewGroup
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.viewinterop.AndroidView

private fun css(argb: Int) = "#%06X".format(argb and 0xFFFFFF)

/** Puts a mail body in a document that may load nothing and run nothing. */
internal fun wrapHtml(body: String, textArgb: Int, linkArgb: Int): String = """<!doctype html>
<html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
body { margin: 0; color: ${css(textArgb)}; background: transparent; font: 16px/1.5 sans-serif; overflow-wrap: break-word; }
a { color: ${css(linkArgb)}; }
img, table { max-width: 100%; }
h1, h2, h3 { line-height: 1.25; }
td { padding: 4px 0; }
</style></head><body>$body</body></html>"""

/** Only a tapped web or mail link leaves the app; the view itself never navigates. */
private object ExternalLinks : WebViewClient() {
    private val schemes = setOf("http", "https", "mailto")

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
        val uri = request.url
        if (request.hasGesture() && uri.scheme?.lowercase() in schemes) {
            runCatching {
                view.context.startActivity(Intent(Intent.ACTION_VIEW, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
        }
        return true
    }
}

/**
 * An HTML mail body: JavaScript off, no file or content access, and the network blocked unless the user asked for this
 * message's pictures. [rendered] is the sanitised document; without it [html] is wrapped as it is, which only demo mail
 * does.
 */
@Composable
fun HtmlBody(html: String, modifier: Modifier = Modifier, rendered: RenderedMail? = null, allowRemote: Boolean = false) {
    val text = MaterialTheme.colorScheme.onSurface.toArgb()
    val link = MaterialTheme.colorScheme.primary.toArgb()
    val zoom = (LocalDensity.current.fontScale * 100).toInt()
    val document = rendered?.document ?: remember(html, text, link) { wrapHtml(html, text, link) }
    AndroidView(
        modifier = modifier.fillMaxWidth().clipToBounds(),
        factory = { context ->
            WebView(context).apply {
                // Full width, as tall as the mail.
                layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
                setBackgroundColor(Color.TRANSPARENT)
                settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                settings.javaScriptEnabled = false
                settings.blockNetworkLoads = true
                settings.blockNetworkImage = true
                settings.allowFileAccess = false
                settings.allowContentAccess = false
                settings.domStorageEnabled = false
                webViewClient = ExternalLinks
            }
        },
        update = { view ->
            view.settings.textZoom = zoom
            view.settings.blockNetworkLoads = !allowRemote
            view.settings.blockNetworkImage = !allowRemote
            if (view.tag != document) {
                view.tag = document
                view.loadDataWithBaseURL(null, document, "text/html", "utf-8", null)
            }
        },
        onRelease = { it.destroy() },
    )
}
