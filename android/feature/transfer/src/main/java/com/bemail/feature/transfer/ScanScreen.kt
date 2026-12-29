package com.bemail.feature.transfer

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS
import android.util.Size
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import androidx.compose.foundation.border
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.NoteLine
import com.bemail.core.designsystem.component.PillButton
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.model.TransferCode
import java.util.concurrent.Executors

private fun Context.mayUseCamera() = checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

/** Reads another device's code with the camera. Pictures are looked at in memory and never kept. */
@Composable
fun ScanScreen(onBack: () -> Unit, onScanned: (String) -> Unit) {
    val context = LocalContext.current
    val activity = LocalActivity.current
    val listState = rememberLazyListState()
    val scheme = MaterialTheme.colorScheme
    val hasCamera = remember { context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) }
    var allowed by remember { mutableStateOf(context.mayUseCamera()) }
    var asked by rememberSaveable { mutableStateOf(false) }
    var broken by remember { mutableStateOf(false) }
    var hint by remember { mutableStateOf<String?>(null) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it }
    LaunchedEffect(Unit) {
        if (hasCamera && !allowed && !asked) {
            asked = true
            ask.launch(Manifest.permission.CAMERA)
        }
    }
    // It may have been allowed in the system's settings meanwhile.
    LifecycleResumeEffect(Unit) {
        allowed = context.mayUseCamera()
        onPauseOrDispose { }
    }
    HidingTopBarScaffold(
        listState = listState,
        topBar = { PillTopBar("Scan a code", navigation = { PillIconButton(LineIcons.Back, "Back", onBack) }) },
    ) { padding ->
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
            item(key = "camera") {
                when {
                    !hasCamera || broken -> EmptyState(
                        BeIcons.Device, "The camera cannot be used",
                        "Add the account by hand instead: go back and choose your provider.",
                    )
                    allowed -> AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp)) {
                        Column(
                            Modifier.fillMaxWidth().padding(20.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(16.dp),
                        ) {
                            Camera(
                                onText = { text ->
                                    val problem = problemOf(TransferCode.decode(text))
                                    if (problem == null) onScanned(text) else hint = problem
                                    problem == null
                                },
                                onBroken = { broken = true },
                                Modifier.widthIn(max = 420.dp).fillMaxWidth(),
                            )
                            Text(
                                hint ?: "Hold the camera over the code. On the other device it is under Accounts, Set up another device.",
                                Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                                style = MaterialTheme.typography.bodyLarge,
                                color = if (hint == null) scheme.onSurface else scheme.error,
                                textAlign = TextAlign.Center,
                            )
                        }
                    }
                    else -> Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        EmptyState(BeIcons.Qr, "beMAIL needs the camera for this", "Only to read the code, and only while this screen is open.")
                        PillButton(
                            "Allow the camera",
                            {
                                // Android stops asking after two refusals; then only its settings help.
                                if (!asked || activity?.shouldShowRequestPermissionRationale(Manifest.permission.CAMERA) == true) {
                                    asked = true
                                    ask.launch(Manifest.permission.CAMERA)
                                } else {
                                    context.startActivity(
                                        Intent(ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
                                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                                    )
                                }
                            },
                            Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
            item(key = "note") {
                NoteLine(BeIcons.Lock, AppTheme.extended.success, "The picture stays in this app’s memory. It is not saved or sent.")
            }
        }
    }
}

/** [onText] gets each text read, on the main thread, until it returns true. */
@Composable
private fun Camera(onText: (String) -> Boolean, onBroken: () -> Unit, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val text by rememberUpdatedState(onText)
    val broken by rememberUpdatedState(onBroken)
    val controller = remember { LifecycleCameraController(context) }
    DisposableEffect(controller, owner) {
        val main = ContextCompat.getMainExecutor(context)
        val reader = Executors.newSingleThreadExecutor()
        var open = true
        controller.setEnabledUseCases(CameraController.IMAGE_ANALYSIS)
        // The usual 640 x 480 is too coarse for a code with several accounts.
        controller.imageAnalysisResolutionSelector = ResolutionSelector.Builder()
            .setResolutionStrategy(ResolutionStrategy(Size(1280, 720), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER))
            .build()
        controller.imageAnalysisBackpressureStrategy = ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST
        controller.setImageAnalysisAnalyzer(reader) { image ->
            val found = image.use(::read)
            if (found != null) main.execute { if (open && text(found)) open = false }
        }
        controller.initializationFuture.addListener(
            {
                if (open) {
                    try {
                        controller.initializationFuture.get()
                        if (!controller.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) {
                            controller.cameraSelector = CameraSelector.DEFAULT_FRONT_CAMERA
                        }
                        controller.bindToLifecycle(owner)
                    } catch (e: Exception) {
                        broken()
                    }
                }
            },
            main,
        )
        onDispose {
            open = false
            controller.clearImageAnalysisAnalyzer()
            controller.unbind()
            reader.shutdown()
        }
    }
    val shape = RoundedCornerShape(18.dp)
    Box(
        modifier.aspectRatio(1f).clip(shape).border(3.dp, MaterialTheme.colorScheme.primary, shape)
            .semantics { contentDescription = "Camera" },
    ) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = {
                PreviewView(it).apply {
                    // A texture, so that it keeps its round corners and moves with the page.
                    implementationMode = PreviewView.ImplementationMode.COMPATIBLE
                    scaleType = PreviewView.ScaleType.FILL_CENTER
                    this.controller = controller
                }
            },
        )
    }
}

private fun read(image: ImageProxy): String? {
    val grey = image.planes[0]
    val bytes = ByteArray(grey.buffer.remaining())
    grey.buffer.get(bytes)
    return readQr(bytes, grey.rowStride, image.width, image.height)
}
