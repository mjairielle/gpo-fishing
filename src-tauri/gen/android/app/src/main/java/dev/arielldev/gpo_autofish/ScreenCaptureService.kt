package dev.arielldev.gpo_autofish

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.content.res.Configuration
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.view.Display

class ScreenCaptureService : Service() {
    companion object {
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_RESULT_DATA = "result_data"
        private const val CHANNEL_ID = "gpo_autofish_capture"
        private const val NOTIF_ID = 1001

        @Volatile
        var isRunning: Boolean = false

        private val bufferLock = Any()
        private var latestRgba: ByteArray? = null
        private var rowScratch: ByteArray? = null
        private var bufW: Int = 0
        private var bufH: Int = 0

        fun grabRgba(x: Int, y: Int, w: Int, h: Int): ByteArray? {
            if (!isRunning || w <= 0 || h <= 0) return null
            synchronized(bufferLock) {
                val src = latestRgba ?: return null
                val sw = bufW
                val sh = bufH
                if (sw <= 0 || sh <= 0) return null

                val out = ByteArray(w * h * 4)
                val x0 = x.coerceIn(0, sw)
                val y0 = y.coerceIn(0, sh)
                val x1 = (x + w).coerceIn(0, sw)
                val y1 = (y + h).coerceIn(0, sh)
                if (x1 <= x0 || y1 <= y0) return out

                val copyW = x1 - x0
                val ox = x0 - x
                val oy = y0 - y
                for (row in y0 until y1) {
                    val srcOffset = (row * sw + x0) * 4
                    val dstOffset = ((oy + (row - y0)) * w + ox) * 4
                    System.arraycopy(src, srcOffset, out, dstOffset, copyW * 4)
                    var a = dstOffset + 3
                    val end = dstOffset + copyW * 4
                    while (a < end) {
                        out[a] = 0xFF.toByte()
                        a += 4
                    }
                }
                return out
            }
        }

        private fun updateFrame(reader: ImageReader) {
            val image = try {
                reader.acquireLatestImage()
            } catch (_: IllegalStateException) {
                null
            } ?: return

            try {
                val w = image.width
                val h = image.height
                val plane = image.planes[0]
                val buf = plane.buffer
                val rowStride = plane.rowStride
                val pixelStride = plane.pixelStride
                val tightSize = w * h * 4

                synchronized(bufferLock) {
                    var dst = latestRgba
                    if (dst == null || dst.size != tightSize) {
                        dst = ByteArray(tightSize)
                        latestRgba = dst
                    }
                    buf.rewind()
                    if (pixelStride == 4 && rowStride == w * 4) {
                        buf.get(dst, 0, tightSize)
                    } else if (pixelStride == 4) {
                        val rowBytes = w * 4
                        var scratch = rowScratch
                        if (scratch == null || scratch.size < rowStride) {
                            scratch = ByteArray(rowStride)
                            rowScratch = scratch
                        }
                        val remaining = buf.remaining()
                        for (row in 0 until h) {
                            val pos = row * rowStride
                            if (pos + rowBytes > remaining) break
                            buf.position(pos)
                            buf.get(scratch, 0, rowBytes)
                            System.arraycopy(scratch, 0, dst, row * rowBytes, rowBytes)
                        }
                    } else {
                        val rowBytes = w * pixelStride
                        var scratch = rowScratch
                        if (scratch == null || scratch.size < rowBytes) {
                            scratch = ByteArray(rowBytes)
                            rowScratch = scratch
                        }
                        for (row in 0 until h) {
                            val pos = row * rowStride
                            if (pos + rowBytes > buf.limit()) break
                            buf.position(pos)
                            buf.get(scratch, 0, rowBytes)
                            val dstRow = row * w * 4
                            for (col in 0 until w) {
                                val s = col * pixelStride
                                val d = dstRow + col * 4
                                dst[d] = scratch[s]
                                dst[d + 1] = scratch[s + 1]
                                dst[d + 2] = scratch[s + 2]
                                dst[d + 3] = 0xFF.toByte()
                            }
                        }
                    }
                    bufW = w
                    bufH = h
                }
            } finally {
                image.close()
            }
        }
    }

    private var bgThread: HandlerThread? = null
    private var bgHandler: Handler? = null
    private var mediaProjection: MediaProjection? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var imageReader: ImageReader? = null
    private var displayManager: DisplayManager? = null
    private var currentW: Int = 0
    private var currentH: Int = 0
    private var currentDpi: Int = 0

    private val projectionCallback = object : MediaProjection.Callback() {
        override fun onStop() {
            stopCapture()
            stopSelf()
        }
    }

    private val displayListener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(displayId: Int) {}
        override fun onDisplayRemoved(displayId: Int) {}
        override fun onDisplayChanged(displayId: Int) {
            if (displayId == Display.DEFAULT_DISPLAY) {
                resizeIfNeeded()
            }
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        val thread = HandlerThread("gpo-capture").apply { start() }
        bgThread = thread
        bgHandler = Handler(thread.looper)
        displayManager = getSystemService(Context.DISPLAY_SERVICE) as DisplayManager
        displayManager?.registerDisplayListener(displayListener, bgHandler)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        ensureNotificationChannel()
        val notification = buildNotification()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(NOTIF_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION)
        } else {
            startForeground(NOTIF_ID, notification)
        }

        val resultCode = intent?.getIntExtra(EXTRA_RESULT_CODE, Activity.RESULT_CANCELED) ?: Activity.RESULT_CANCELED
        val data: Intent? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent?.getParcelableExtra(EXTRA_RESULT_DATA, Intent::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent?.getParcelableExtra(EXTRA_RESULT_DATA)
        }

        if (resultCode != Activity.RESULT_OK || data == null) {
            stopSelf()
            return START_NOT_STICKY
        }

        stopCapture()
        val mpm = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val projection = mpm.getMediaProjection(resultCode, data) ?: run {
            stopSelf()
            return START_NOT_STICKY
        }

        val handler = bgHandler ?: return START_NOT_STICKY
        projection.registerCallback(projectionCallback, handler)

        val (w, h, dpi) = NativeBridge.screenMetrics(this)
        val safeW = w.coerceAtLeast(1)
        val safeH = h.coerceAtLeast(1)
        val reader = ImageReader.newInstance(safeW, safeH, PixelFormat.RGBA_8888, 2)
        reader.setOnImageAvailableListener({ r -> updateFrame(r) }, handler)

        val display = projection.createVirtualDisplay(
            "GpoAutofish",
            safeW,
            safeH,
            dpi.coerceAtLeast(1),
            DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
            reader.surface,
            null,
            handler
        )

        mediaProjection = projection
        imageReader = reader
        virtualDisplay = display
        currentW = safeW
        currentH = safeH
        currentDpi = dpi.coerceAtLeast(1)
        isRunning = true
        NativeBridge.notifyPermsChanged()
        return START_NOT_STICKY
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        resizeIfNeeded()
    }

    private fun resizeIfNeeded() {
        val display = virtualDisplay ?: return
        val handler = bgHandler ?: return
        val (w, h, dpi) = NativeBridge.screenMetrics(this)
        val safeW = w.coerceAtLeast(1)
        val safeH = h.coerceAtLeast(1)
        val safeDpi = dpi.coerceAtLeast(1)
        if (safeW == currentW && safeH == currentH && safeDpi == currentDpi) return

        val newReader = ImageReader.newInstance(safeW, safeH, PixelFormat.RGBA_8888, 2)
        newReader.setOnImageAvailableListener({ r -> updateFrame(r) }, handler)
        val oldReader = imageReader
        display.resize(safeW, safeH, safeDpi)
        display.setSurface(newReader.surface)
        imageReader = newReader
        currentW = safeW
        currentH = safeH
        currentDpi = safeDpi
        synchronized(bufferLock) {
            latestRgba = null
            bufW = 0
            bufH = 0
        }
        oldReader?.close()
    }

    private fun stopCapture() {
        isRunning = false
        virtualDisplay?.release()
        virtualDisplay = null
        imageReader?.close()
        imageReader = null
        mediaProjection?.unregisterCallback(projectionCallback)
        mediaProjection?.stop()
        mediaProjection = null
        synchronized(bufferLock) {
            latestRgba = null
            bufW = 0
            bufH = 0
        }
        NativeBridge.notifyPermsChanged()
    }

    override fun onDestroy() {
        displayManager?.unregisterDisplayListener(displayListener)
        stopCapture()
        bgThread?.quitSafely()
        bgThread = null
        bgHandler = null
        super.onDestroy()
    }

    private fun ensureNotificationChannel() {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (nm.getNotificationChannel(CHANNEL_ID) == null) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "Screen Capture",
                NotificationManager.IMPORTANCE_LOW
            )
            nm.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(): Notification {
        return Notification.Builder(this, CHANNEL_ID)
            .setContentTitle("GPO Autofish")
            .setContentText("Screen capture active")
            .setSmallIcon(R.mipmap.ic_launcher)
            .setOngoing(true)
            .build()
    }
}
