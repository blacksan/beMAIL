package com.bemail.feature.message

import android.content.Intent
import android.graphics.Color
import android.view.ViewGroup
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.viewinterop.AndroidView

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
 * message's pictures.
 */
@Composable
fun HtmlBody(rendered: RenderedMail, modifier: Modifier = Modifier, allowRemote: Boolean = false) {
    val zoom = (LocalDensity.current.fontScale * 100).toInt()
    val document = rendered.document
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
