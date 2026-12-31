package dev.arielldev.gpo_autofish

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.graphics.Path
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.accessibility.AccessibilityEvent

class TouchAccessibilityService : AccessibilityService() {
    companion object {
        private const val SLICE_MS = 32L
        private const val ROLLOVER_MS = 50_000L

        @Volatile
        var instance: TouchAccessibilityService? = null

        @Volatile
        var isRobloxForeground: Boolean = false
    }

    private val mainHandler = Handler(Looper.getMainLooper())
    private var wantHold: Boolean = false
    private var strokeActive: Boolean = false
    private var lastStroke: GestureDescription.StrokeDescription? = null
    private var targetX: Float = 0f
    private var targetY: Float = 0f
    private var lastX: Float = 0f
    private var lastY: Float = 0f
    private var holdStartedAt: Long = 0L

    private val retryRunnable = Runnable {
        if (wantHold && !strokeActive) {
            beginStroke()
        }
    }

    private val gestureCallback = object : GestureResultCallback() {
        override fun onCompleted(gestureDescription: GestureDescription?) {
            val prev = lastStroke ?: run {
                strokeActive = false
                if (wantHold) beginStroke()
                return
            }
            if (wantHold) {
                if (SystemClock.uptimeMillis() - holdStartedAt >= ROLLOVER_MS) {
                    val endPath = stepPath(lastX, lastY, targetX, targetY)
                    val endStroke = prev.continueStroke(endPath, 0L, 1L, false)
                    lastStroke = null
                    strokeActive = false
                    dispatchGesture(
                        GestureDescription.Builder().addStroke(endStroke).build(),
                        object : GestureResultCallback() {
                            override fun onCompleted(gd: GestureDescription?) {
                                if (wantHold && !strokeActive) beginStroke()
                            }

                            override fun onCancelled(gd: GestureDescription?) {
                                if (wantHold && !strokeActive) mainHandler.postDelayed(retryRunnable, 16L)
                            }
                        },
                        mainHandler
                    )
                } else {
                    continueHold(prev)
                }
            } else {
                releaseStroke(prev)
            }
        }

        override fun onCancelled(gestureDescription: GestureDescription?) {
            lastStroke = null
            strokeActive = false
            if (wantHold) {
                mainHandler.postDelayed(retryRunnable, 16L)
            }
        }
    }

    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
        NativeBridge.notifyPermsChanged()
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event?.eventType != AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED) return
        val pkg = event.packageName?.toString() ?: return
        if (pkg == "com.android.systemui" || pkg == applicationContext.packageName) return
        isRobloxForeground = pkg == NativeBridge.ROBLOX_PACKAGE
    }

    override fun onInterrupt() {
        mainHandler.post {
            wantHold = false
            lastStroke = null
            strokeActive = false
        }
    }

    override fun onDestroy() {
        mainHandler.removeCallbacks(retryRunnable)
        wantHold = false
        lastStroke = null
        strokeActive = false
        isRobloxForeground = false
        instance = null
        NativeBridge.notifyPermsChanged()
        super.onDestroy()
    }

    fun setTouchHold(x: Int, y: Int, down: Boolean) {
        val (w, h, _) = NativeBridge.screenMetrics(this)
        val cx = x.coerceIn(0, (w - 1).coerceAtLeast(0)).toFloat()
        val cy = y.coerceIn(0, (h - 1).coerceAtLeast(0)).toFloat()
        mainHandler.post {
            targetX = cx
            targetY = cy
            wantHold = down
            if (down && !strokeActive) {
                mainHandler.removeCallbacks(retryRunnable)
                beginStroke()
            }
        }
    }

    private fun beginStroke() {
        val path = Path().apply { moveTo(targetX, targetY) }
        val stroke = GestureDescription.StrokeDescription(path, 0L, SLICE_MS, true)
        lastX = targetX
        lastY = targetY
        lastStroke = stroke
        strokeActive = true
        holdStartedAt = SystemClock.uptimeMillis()
        val ok = dispatchGesture(GestureDescription.Builder().addStroke(stroke).build(), gestureCallback, mainHandler)
        if (!ok) {
            lastStroke = null
            strokeActive = false
            if (wantHold) {
                mainHandler.postDelayed(retryRunnable, 16L)
            }
        }
    }

    private fun continueHold(prev: GestureDescription.StrokeDescription) {
        val tx = targetX
        val ty = targetY
        val path = stepPath(lastX, lastY, tx, ty)
        val next = prev.continueStroke(path, 0L, SLICE_MS, true)
        lastX = tx
        lastY = ty
        lastStroke = next
        val ok = dispatchGesture(GestureDescription.Builder().addStroke(next).build(), gestureCallback, mainHandler)
        if (!ok) {
            lastStroke = null
            strokeActive = false
            if (wantHold) {
                mainHandler.postDelayed(retryRunnable, 16L)
            }
        }
    }

    private fun releaseStroke(prev: GestureDescription.StrokeDescription) {
        val tx = targetX
        val ty = targetY
        val path = stepPath(lastX, lastY, tx, ty)
        val end = prev.continueStroke(path, 0L, 1L, false)
        lastStroke = null
        strokeActive = false
        dispatchGesture(GestureDescription.Builder().addStroke(end).build(), null, mainHandler)
    }

    private fun stepPath(x0: Float, y0: Float, x1: Float, y1: Float): Path {
        return Path().apply {
            moveTo(x0, y0)
            if (x1 != x0 || y1 != y0) {
                lineTo(x1, y1)
            }
        }
    }
}
