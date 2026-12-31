package dev.arielldev.gpo_autofish

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.TextView

class FloatingHudOverlay(private val context: Context) {
    private val wm = context.getSystemService(Context.WINDOW_SERVICE) as WindowManager
    private var root: LinearLayout? = null
    private var dotView: View? = null
    private var statusView: TextView? = null
    private var fishView: TextView? = null
    private var toggleBtn: TextView? = null
    private var stopBtn: TextView? = null
    private var layoutParams: WindowManager.LayoutParams? = null

    private fun dp(value: Float): Int {
        return TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value, context.resources.displayMetrics).toInt()
    }

    @SuppressLint("ClickableViewAccessibility")
    fun show() {
        if (root != null) return

        val bg = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(22f).toFloat()
            setColor(Color.parseColor("#E612151C"))
            setStroke(dp(1f), Color.parseColor("#33FFFFFF"))
        }

        val container = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = bg
            setPadding(dp(12f), dp(6f), dp(8f), dp(6f))
        }

        val dot = View(context).apply {
            val circle = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Color.parseColor("#5F6675"))
            }
            background = circle
            layoutParams = LinearLayout.LayoutParams(dp(9f), dp(9f)).apply {
                marginEnd = dp(8f)
            }
        }

        val textCol = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                marginEnd = dp(10f)
            }
        }

        val status = TextView(context).apply {
            text = "Idle"
            setTextColor(Color.parseColor("#E8EAF0"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.DEFAULT_BOLD
            maxLines = 1
        }

        val fish = TextView(context).apply {
            text = "0 fish"
            setTextColor(Color.parseColor("#9AA1B2"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10f)
            typeface = Typeface.MONOSPACE
            maxLines = 1
        }

        textCol.addView(status)
        textCol.addView(fish)

        val toggle = pillButton("▶", "#2622C55E", "#22C55E") {
            NativeBridge.nativeOnHudToggle()
        }
        val stop = pillButton("■", "#26EF4444", "#EF4444") {
            NativeBridge.nativeOnHudStop()
        }.apply {
            visibility = View.GONE
        }
        val edit = pillButton("Edit", "#1AFFFFFF", "#E8EAF0") {
            NativeBridge.nativeOnHudEditRegions()
        }
        val app = pillButton("App", "#264F8CFF", "#4F8CFF") {
            NativeBridge.bringAppToFront()
        }

        container.addView(dot)
        container.addView(textCol)
        container.addView(toggle)
        container.addView(stop)
        container.addView(edit)
        container.addView(app)

        val params = WindowManager.LayoutParams(
            WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = dp(24f)
            y = dp(48f)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }

        var startX = 0
        var startY = 0
        var touchX = 0f
        var touchY = 0f
        val dragListener = View.OnTouchListener { _, ev ->
            when (ev.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    startX = params.x
                    startY = params.y
                    touchX = ev.rawX
                    touchY = ev.rawY
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    params.x = startX + (ev.rawX - touchX).toInt()
                    params.y = startY + (ev.rawY - touchY).toInt()
                    wm.updateViewLayout(container, params)
                    true
                }
                else -> false
            }
        }
        dot.setOnTouchListener(dragListener)
        textCol.setOnTouchListener(dragListener)

        wm.addView(container, params)
        root = container
        dotView = dot
        statusView = status
        fishView = fish
        toggleBtn = toggle
        stopBtn = stop
        layoutParams = params
    }

    fun hide() {
        val view = root ?: return
        runCatching { wm.removeView(view) }
        root = null
        dotView = null
        statusView = null
        fishView = null
        toggleBtn = null
        stopBtn = null
        layoutParams = null
    }

    fun update(label: String, active: Boolean, fish: Int) {
        statusView?.text = label
        fishView?.text = "$fish fish"
        val dotColor = when {
            active -> Color.parseColor("#22C55E")
            label == "Paused" -> Color.parseColor("#F59E0B")
            else -> Color.parseColor("#5F6675")
        }
        (dotView?.background as? GradientDrawable)?.setColor(dotColor)

        val toggle = toggleBtn
        if (toggle != null) {
            toggle.text = if (active) "❚❚" else "▶"
            toggle.setTextColor(Color.parseColor(if (active) "#F59E0B" else "#22C55E"))
            (toggle.background as? GradientDrawable)?.setColor(Color.parseColor(if (active) "#26F59E0B" else "#2622C55E"))
        }
        stopBtn?.visibility = if (active || label == "Paused") View.VISIBLE else View.GONE
    }

    private fun pillButton(label: String, bgHex: String, fgHex: String, onClick: () -> Unit): TextView {
        val bg = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(14f).toFloat()
            setColor(Color.parseColor(bgHex))
        }
        return TextView(context).apply {
            text = label
            setTextColor(Color.parseColor(fgHex))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = bg
            setPadding(dp(9f), dp(6f), dp(9f), dp(6f))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                dp(30f)
            ).apply {
                marginStart = dp(5f)
            }
            setOnClickListener { onClick() }
        }
    }
}
