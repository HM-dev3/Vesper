package com.vesper.vesper

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.FrameLayout
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.qrcode.QRCodeReader
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executor
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

class VesperQrScannerActivity : ComponentActivity() {
    companion object {
        const val EXTRA_RESULT = "qr_result"
        private const val CAMERA_REQUEST = 0x5701
        private const val DECODE_INTERVAL_MS = 90L
    }

    private lateinit var previewView: PreviewView
    private lateinit var status: TextView
    private lateinit var overlay: QrOverlay
    private lateinit var cameraExecutor: ExecutorService
    private var cameraProvider: ProcessCameraProvider? = null
    private var handled = false
    private var lastDecode = 0L
    private val reader = QRCodeReader()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        cameraExecutor = Executors.newSingleThreadExecutor()
        buildInterface()
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            startCamera()
        } else {
            requestPermissions(arrayOf(Manifest.permission.CAMERA), CAMERA_REQUEST)
        }
    }

    private fun buildInterface() {
        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.rgb(9, 9, 11))
        }
        previewView = PreviewView(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            )
            scaleType = PreviewView.ScaleType.FILL_CENTER
        }
        root.addView(previewView)
        overlay = QrOverlay(this)
        root.addView(
            overlay,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            ),
        )
        val title = TextView(this).apply {
            text = VesperNativeStrings.qrTitle(this@VesperQrScannerActivity)
            setTextColor(Color.rgb(244, 241, 236))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            letterSpacing = 0.12f
            gravity = Gravity.CENTER
            setPadding(dp(18), dp(14), dp(18), dp(14))
        }
        root.addView(
            title,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP,
            ).apply { topMargin = dp(24) },
        )
        val cancel = TextView(this).apply {
            text = VesperNativeStrings.cancel(this@VesperQrScannerActivity)
            setTextColor(Color.rgb(244, 241, 236))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            letterSpacing = 0.08f
            gravity = Gravity.CENTER
            setBackgroundColor(Color.argb(120, 26, 26, 32))
            setPadding(dp(14), dp(10), dp(14), dp(10))
            setOnClickListener {
                setResult(Activity.RESULT_CANCELED)
                finish()
            }
        }
        root.addView(
            cancel,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP or Gravity.END,
            ).apply {
                topMargin = dp(18)
                marginEnd = dp(18)
            },
        )
        status = TextView(this).apply {
            text = VesperNativeStrings.qrHint(this@VesperQrScannerActivity)
            setTextColor(Color.rgb(161, 157, 153))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            gravity = Gravity.CENTER
            setPadding(dp(24), dp(14), dp(24), dp(24))
        }
        root.addView(
            status,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM,
            ).apply { bottomMargin = dp(28) },
        )
        setContentView(root)
    }

    private fun startCamera() {
        status.text = VesperNativeStrings.qrHint(this)
        val executor = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            mainExecutor
        } else {
            Executor { command -> runOnUiThread(command) }
        }
        val future = ProcessCameraProvider.getInstance(this)
        future.addListener(
            {
                try {
                    val provider = future.get()
                    cameraProvider = provider
                    val preview = Preview.Builder().build().also {
                        it.setSurfaceProvider(previewView.surfaceProvider)
                    }
                    val analysis = ImageAnalysis.Builder()
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                    analysis.setAnalyzer(cameraExecutor) { imageProxy ->
                        analyzeFrame(imageProxy)
                    }
                    provider.unbindAll()
                    provider.bindToLifecycle(
                        this,
                        CameraSelector.DEFAULT_BACK_CAMERA,
                        preview,
                        analysis,
                    )
                } catch (error: Exception) {
                    status.text = if (VesperNativeStrings.language(this) == "fa_AF") "کمره در دسترس نیست: ${error.message ?: "خطای نامعلوم"}" else "Camera unavailable: ${error.message ?: "unknown error"}"
                }
            },
            executor,
        )
    }

    @Suppress("UnsafeOptInUsageError")
    private fun analyzeFrame(imageProxy: ImageProxy) {
        val now = SystemClock.elapsedRealtime()
        if (handled || now - lastDecode < DECODE_INTERVAL_MS) {
            imageProxy.close()
            return
        }
        lastDecode = now
        try {
            val image = imageProxy.image ?: return
            val plane = image.planes.firstOrNull() ?: return
            val buffer = plane.buffer
            buffer.rewind()
            val data = ByteArray(plane.rowStride * image.height)
            buffer.get(data, 0, minOf(buffer.remaining(), data.size))
            val source = PlanarYUVLuminanceSource(
                data,
                plane.rowStride,
                image.height,
                0,
                0,
                image.width,
                image.height,
                false,
            )
            val hints = mapOf(
                DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
                DecodeHintType.TRY_HARDER to true,
            )
            val result = reader.decode(BinaryBitmap(HybridBinarizer(source)), hints)
            val text = result.text?.trim().orEmpty()
            if (text.isNotEmpty()) {
                handled = true
                runOnUiThread {
                    cameraProvider?.unbindAll()
                    setResult(
                        Activity.RESULT_OK,
                        Intent().putExtra(EXTRA_RESULT, text),
                    )
                    finish()
                }
            }
        } catch (_: Exception) {
        } finally {
            imageProxy.close()
        }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == CAMERA_REQUEST) {
            if (grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) {
                startCamera()
            } else {
                status.text = VesperNativeStrings.qrPermission(this)
            }
        }
    }

    override fun onDestroy() {
        cameraProvider?.unbindAll()
        cameraExecutor.shutdownNow()
        super.onDestroy()
    }

    private fun dp(value: Int): Int = (value * resources.displayMetrics.density).toInt()
}

private class QrOverlay(context: android.content.Context) : View(context) {
    private val dim = Paint().apply { color = Color.argb(172, 9, 9, 11) }
    private val frame = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(255, 255, 255)
        style = Paint.Style.STROKE
        strokeWidth = 4f * resources.displayMetrics.density
        strokeCap = Paint.Cap.ROUND
    }
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(220, 244, 241, 236)
        strokeWidth = 1.5f * resources.displayMetrics.density
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        val side = minOf(width, height) * 0.68f
        val left = (width - side) / 2f
        val top = (height - side) / 2f
        val right = left + side
        val bottom = top + side
        canvas.drawRect(0f, 0f, width.toFloat(), top, dim)
        canvas.drawRect(0f, bottom, width.toFloat(), height.toFloat(), dim)
        canvas.drawRect(0f, top, left, bottom, dim)
        canvas.drawRect(right, top, width.toFloat(), bottom, dim)
        val corner = side * 0.12f
        val rect = RectF(left, top, right, bottom)
        canvas.drawLine(rect.left, rect.top + corner, rect.left, rect.top, frame)
        canvas.drawLine(rect.left, rect.top, rect.left + corner, rect.top, frame)
        canvas.drawLine(rect.right - corner, rect.top, rect.right, rect.top, frame)
        canvas.drawLine(rect.right, rect.top, rect.right, rect.top + corner, frame)
        canvas.drawLine(rect.left, rect.bottom - corner, rect.left, rect.bottom, frame)
        canvas.drawLine(rect.left, rect.bottom, rect.left + corner, rect.bottom, frame)
        canvas.drawLine(rect.right - corner, rect.bottom, rect.right, rect.bottom, frame)
        canvas.drawLine(rect.right, rect.bottom - corner, rect.right, rect.bottom, frame)
        canvas.drawLine(rect.left + 18f, rect.centerY(), rect.right - 18f, rect.centerY(), line)
    }
}
