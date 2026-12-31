package dev.arielldev.gpo_autofish

import android.content.Context
import android.content.Intent
import android.graphics.Rect
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.DisplayMetrics
import android.view.WindowManager
import java.lang.ref.WeakReference
import java.util.concurrent.atomic.AtomicBoolean

object NativeBridge {
    const val ROBLOX_PACKAGE = "com.roblox.client"

    private val mainHandler = Handler(Looper.getMainLooper())
    private val nativeBound = AtomicBoolean(false)

    @Volatile
    private var appContext: Context? = null

    @Volatile
    private var activityRef: WeakReference<MainActivity>? = null

    private var hudOverlay: FloatingHudOverlay? = null
    private var pickerOverlay: OverlayPickerView? = null

    @Volatile
    private var hudVisibleState: Boolean = false

    @JvmStatic
    external fun nativeInit()

    @JvmStatic
    external fun nativeOnHudToggle()

    @JvmStatic
    external fun nativeOnHudStop()

    @JvmStatic
    external fun nativeOnHudEditRegions()

    @JvmStatic
    external fun nativeOnOverlayCommitRegion(target: String, x: Float, y: Float, w: Float, h: Float)

    @JvmStatic
    external fun nativeOnOverlayCommitPoint(target: String, x: Float, y: Float)

    @JvmStatic
    external fun nativeOnOverlayCommitRegions(
        bx: Float, by: Float, bw: Float, bh: Float,
        dx: Float, dy: Float, dw: Float, dh: Float
    )

    @JvmStatic
    external fun nativeOnOverlayCancel()

    @JvmStatic
    external fun nativeOnPermsChanged()

    fun attachActivity(activity: MainActivity) {
        appContext = activity.applicationContext
        activityRef = WeakReference(activity)
    }

    fun bindNative() {
        if (nativeBound.compareAndSet(false, true)) {
            nativeInit()
        }
    }

    fun notifyPermsChanged() {
        if (nativeBound.get()) {
            nativeOnPermsChanged()
        }
    }

    fun onActivityFinishing() {
        mainHandler.post {
            pickerOverlay?.dismiss()
            pickerOverlay = null
            hudOverlay?.hide()
            hudOverlay = null
            hudVisibleState = false
        }
    }

    fun contextOrNull(): Context? = appContext

    fun screenMetrics(context: Context): Triple<Int, Int, Int> {
        val wm = context.getSystemService(Context.WINDOW_SERVICE) as WindowManager
        val dpi = context.resources.displayMetrics.densityDpi
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val bounds: Rect = wm.currentWindowMetrics.bounds
            Triple(bounds.width(), bounds.height(), dpi)
        } else {
            val dm = DisplayMetrics()
            @Suppress("DEPRECATION")
            wm.defaultDisplay.getRealMetrics(dm)
            Triple(dm.widthPixels, dm.heightPixels, dm.densityDpi)
        }
    }

    fun bringAppToFront() {
        val ctx = appContext ?: return
        val intent = Intent(ctx, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        }
        ctx.startActivity(intent)
    }

    @JvmStatic
    fun getScreenInfo(): IntArray {
        val ctx = appContext ?: return intArrayOf(0, 0, 0, 0, 0)
        val (w, h, dpi) = screenMetrics(ctx)
        val fg = if (TouchAccessibilityService.isRobloxForeground) 1 else 0
        val cap = if (ScreenCaptureService.isRunning) 1 else 0
        return intArrayOf(w, h, dpi, fg, cap)
    }

    @JvmStatic
    fun grabRgba(x: Int, y: Int, w: Int, h: Int): ByteArray? {
        return ScreenCaptureService.grabRgba(x, y, w, h)
    }

    @JvmStatic
    fun setTouchHold(x: Int, y: Int, down: Boolean) {
        TouchAccessibilityService.instance?.setTouchHold(x, y, down)
    }

    @JvmStatic
    fun getPermissions(): IntArray {
        val ctx = appContext ?: return intArrayOf(0, 0, 0, 0)
        val overlay = if (Settings.canDrawOverlays(ctx)) 1 else 0
        val acc = if (TouchAccessibilityService.instance != null) 1 else 0
        val cap = if (ScreenCaptureService.isRunning) 1 else 0
        val hud = if (hudVisibleState) 1 else 0
        return intArrayOf(overlay, acc, cap, hud)
    }

    @JvmStatic
    fun requestOverlayPermission() {
        val ctx = appContext ?: return
        mainHandler.post {
            val intent = Intent(
                Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                Uri.parse("package:${ctx.packageName}")
            ).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(intent)
        }
    }

    @JvmStatic
    fun openAccessibilitySettings() {
        val ctx = appContext ?: return
        mainHandler.post {
            val intent = Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(intent)
        }
    }

    @JvmStatic
    fun openAppInfoSettings() {
        val ctx = appContext ?: return
        mainHandler.post {
            val intent = Intent(
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                Uri.parse("package:${ctx.packageName}")
            ).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(intent)
        }
    }

    @JvmStatic
    fun requestCapturePermission() {
        mainHandler.post {
            activityRef?.get()?.requestScreenCapture()
        }
    }

    @JvmStatic
    fun launchRoblox(): Boolean {
        val ctx = appContext ?: return false
        val intent = ctx.packageManager.getLaunchIntentForPackage(ROBLOX_PACKAGE) ?: return false
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        ctx.startActivity(intent)
        return true
    }

    @JvmStatic
    fun setHudVisible(visible: Boolean) {
        val ctx = appContext ?: return
        mainHandler.post {
            if (visible && Settings.canDrawOverlays(ctx)) {
                val overlay = hudOverlay ?: FloatingHudOverlay(ctx).also { hudOverlay = it }
                overlay.show()
                hudVisibleState = true
            } else {
                hudOverlay?.hide()
                hudVisibleState = false
            }
            notifyPermsChanged()
        }
    }

    @JvmStatic
    fun updateHud(label: String, active: Boolean, fish: Int) {
        mainHandler.post {
            hudOverlay?.update(label, active, fish)
        }
    }

    @JvmStatic
    fun openSinglePicker(
        target: String,
        isRegion: Boolean,
        x: Float,
        y: Float,
        w: Float,
        h: Float
    ): Boolean {
        val ctx = appContext ?: return false
        if (!Settings.canDrawOverlays(ctx)) return false
        mainHandler.post {
            pickerOverlay?.dismiss()
            val picker = OverlayPickerView(ctx)
            pickerOverlay = picker
            if (isRegion) {
                picker.showSingleRegion(target, x, y, w, h)
            } else {
                picker.showSinglePoint(target, x, y)
            }
        }
        return true
    }

    @JvmStatic
    fun openRegionsPicker(
        bx: Float, by: Float, bw: Float, bh: Float,
        dx: Float, dy: Float, dw: Float, dh: Float
    ): Boolean {
        val ctx = appContext ?: return false
        if (!Settings.canDrawOverlays(ctx)) return false
        mainHandler.post {
            pickerOverlay?.dismiss()
            val picker = OverlayPickerView(ctx)
            pickerOverlay = picker
            picker.showDualRegions(bx, by, bw, bh, dx, dy, dw, dh)
        }
        return true
    }

    @JvmStatic
    fun closePicker() {
        mainHandler.post {
            pickerOverlay?.dismiss()
            pickerOverlay = null
        }
    }
}
