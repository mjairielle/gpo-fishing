package dev.arielldev.gpo_autofish

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

class OverlayPickerView(private val context: Context) {
    private enum class Mode { SINGLE_POINT, SINGLE_REGION, DUAL_REGIONS }
    private enum class DragKind { NONE, MOVE, DRAW, RESIZE_NW, RESIZE_NE, RESIZE_SW, RESIZE_SE }

    private val wm = context.getSystemService(Context.WINDOW_SERVICE) as WindowManager
    private var root: FrameLayout? = null
    private var mode = Mode.SINGLE_REGION
    private var singleTarget = "bar_region"
    private var activeDual = 0

    private val boxA = RectF(0.546f, 0.322f, 0.667f, 0.758f)
    private val boxB = RectF(0.369f, 0.052f, 0.628f, 0.165f)
    private var pointX = 0.5f
    private var pointY = 0.5f

    private var barChip: TextView? = null
    private var dropChip: TextView? = null
    private var canvasView: PickerCanvas? = null

    private fun dp(value: Float): Int {
        return TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value, context.resources.displayMetrics).toInt()
    }

    fun showSinglePoint(target: String, x: Float, y: Float) {
        mode = Mode.SINGLE_POINT
        singleTarget = target
        pointX = x.coerceIn(0f, 1f)
        pointY = y.coerceIn(0f, 1f)
        attach(targetLabel(target), false)
    }

    fun showSingleRegion(target: String, x: Float, y: Float, w: Float, h: Float) {
        mode = Mode.SINGLE_REGION
        singleTarget = target
        boxA.set(x, y, x + max(0.02f, w), y + max(0.02f, h))
        clampBox(boxA)
        attach(targetLabel(target), false)
    }

    fun showDualRegions(
        bx: Float, by: Float, bw: Float, bh: Float,
        dx: Float, dy: Float, dw: Float, dh: Float
    ) {
        mode = Mode.DUAL_REGIONS
        activeDual = 0
        boxA.set(bx, by, bx + max(0.02f, bw), by + max(0.02f, bh))
        boxB.set(dx, dy, dx + max(0.02f, dw), dy + max(0.02f, dh))
        clampBox(boxA)
        clampBox(boxB)
        attach("Edit areas", true)
    }

    fun dismiss() {
        val v = root ?: return
        runCatching { wm.removeView(v) }
        root = null
        barChip = null
        dropChip = null
        canvasView = null
    }

    private fun attach(title: String, dual: Boolean) {
        dismiss()

        val container = FrameLayout(context)
        val canvas = PickerCanvas(context)
        canvasView = canvas
        container.addView(
            canvas,
            FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT)
        )

        val toolbarBg = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(18f).toFloat()
            setColor(Color.parseColor("#E612151C"))
            setStroke(dp(1f), Color.parseColor("#33FFFFFF"))
        }

        val toolbar = LinearLayout(context).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = toolbarBg
            setPadding(dp(12f), dp(8f), dp(12f), dp(8f))
        }

        val titleView = TextView(context).apply {
            text = title
            setTextColor(Color.parseColor("#E8EAF0"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.DEFAULT_BOLD
            layoutParams = LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT).apply {
                marginEnd = dp(10f)
            }
        }
        toolbar.addView(titleView)

        if (dual) {
            val bChip = chip("Bar", "#4F8CFF") {
                activeDual = 0
                refreshChips()
                canvas.invalidate()
            }
            val dChip = chip("Drop", "#22C55E") {
                activeDual = 1
                refreshChips()
                canvas.invalidate()
            }
            barChip = bChip
            dropChip = dChip
            toolbar.addView(bChip)
            toolbar.addView(dChip)
            refreshChips()
        }

        val cancelBtn = actionBtn("Cancel", "#1AFFFFFF", "#E8EAF0") {
            dismiss()
            NativeBridge.nativeOnOverlayCancel()
        }
        val saveBtn = actionBtn("Save", "#4F8CFF", "#FFFFFF") {
            commit()
        }
        toolbar.addView(cancelBtn)
        toolbar.addView(saveBtn)

        val toolbarParams = FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.WRAP_CONTENT,
            FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
        ).apply {
            bottomMargin = dp(24f)
        }
        container.addView(toolbar, toolbarParams)

        val wmParams = WindowManager.LayoutParams(
            WindowManager.LayoutParams.MATCH_PARENT,
            WindowManager.LayoutParams.MATCH_PARENT,
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
            PixelFormat.TRANSLUCENT
        ).apply {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }

        wm.addView(container, wmParams)
        root = container
    }

    private fun refreshChips() {
        updateChipStyle(barChip, activeDual == 0, "#4F8CFF")
        updateChipStyle(dropChip, activeDual == 1, "#22C55E")
    }

    private fun updateChipStyle(view: TextView?, active: Boolean, hex: String) {
        val bg = view?.background as? GradientDrawable ?: return
        val color = Color.parseColor(hex)
        if (active) {
            bg.setColor(Color.argb(64, Color.red(color), Color.green(color), Color.blue(color)))
            bg.setStroke(dp(1.5f), color)
            view.setTextColor(Color.WHITE)
        } else {
            bg.setColor(Color.parseColor("#14FFFFFF"))
            bg.setStroke(dp(1f), Color.parseColor("#26FFFFFF"))
            view.setTextColor(Color.parseColor("#9AA1B2"))
        }
    }

    private fun commit() {
        val curMode = mode
        val target = singleTarget
        val ax = boxA.left
        val ay = boxA.top
        val aw = max(0.01f, boxA.width())
        val ah = max(0.01f, boxA.height())
        val bx = boxB.left
        val by = boxB.top
        val bw = max(0.01f, boxB.width())
        val bh = max(0.01f, boxB.height())
        val px = pointX
        val py = pointY
        dismiss()
        when (curMode) {
            Mode.SINGLE_POINT -> NativeBridge.nativeOnOverlayCommitPoint(target, px, py)
            Mode.SINGLE_REGION -> NativeBridge.nativeOnOverlayCommitRegion(target, ax, ay, aw, ah)
            Mode.DUAL_REGIONS -> NativeBridge.nativeOnOverlayCommitRegions(ax, ay, aw, ah, bx, by, bw, bh)
        }
    }

    private fun clampBox(r: RectF) {
        val w = r.width().coerceIn(0.02f, 1f)
        val h = r.height().coerceIn(0.02f, 1f)
        val left = r.left.coerceIn(0f, 1f - w)
        val top = r.top.coerceIn(0f, 1f - h)
        r.set(left, top, left + w, top + h)
    }

    private fun chip(label: String, colorHex: String, onClick: () -> Unit): TextView {
        val bg = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(10f).toFloat()
            setColor(Color.parseColor("#14FFFFFF"))
            setStroke(dp(1f), Color.parseColor(colorHex))
        }
        return TextView(context).apply {
            text = label
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = bg
            setPadding(dp(12f), dp(7f), dp(12f), dp(7f))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                marginEnd = dp(6f)
            }
            setOnClickListener { onClick() }
        }
    }

    private fun actionBtn(label: String, bgHex: String, fgHex: String, onClick: () -> Unit): TextView {
        val bg = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(10f).toFloat()
            setColor(Color.parseColor(bgHex))
        }
        return TextView(context).apply {
            text = label
            setTextColor(Color.parseColor(fgHex))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = bg
            setPadding(dp(14f), dp(8f), dp(14f), dp(8f))
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                marginStart = dp(6f)
            }
            setOnClickListener { onClick() }
        }
    }

    private fun targetLabel(target: String): String = when (target) {
        "bar_region" -> "Fishing bar"
        "drop_region" -> "Drop message"
        "fishing_point" -> "Cast point"
        "bait1" -> "Bait slot"
        "bait2" -> "Bait backup"
        else -> target
    }

    private inner class PickerCanvas(ctx: Context) : View(ctx) {
        private val barColor = Color.parseColor("#4F8CFF")
        private val dropColor = Color.parseColor("#22C55E")
        private val handleRadius = dp(28f).toFloat()
        private val drawHandleSize = dp(7f).toFloat()

        private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = dp(2f).toFloat()
        }
        private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
        }
        private val labelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            textSize = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, 11f, resources.displayMetrics)
            typeface = Typeface.MONOSPACE
            color = Color.BLACK
        }

        private var dragKind = DragKind.NONE
        private var startX = 0f
        private var startY = 0f
        private val startBox = RectF()

        override fun onDraw(canvas: Canvas) {
            canvas.drawColor(Color.parseColor("#5505070C"))
            val w = width.toFloat()
            val h = height.toFloat()
            if (w <= 0f || h <= 0f) return

            when (mode) {
                Mode.SINGLE_POINT -> {
                    val px = pointX * w
                    val py = pointY * h
                    strokePaint.color = barColor
                    strokePaint.strokeWidth = dp(2f).toFloat()
                    canvas.drawCircle(px, py, dp(14f).toFloat(), strokePaint)
                    canvas.drawLine(px - dp(22f), py, px + dp(22f), py, strokePaint)
                    canvas.drawLine(px, py - dp(22f), px, py + dp(22f), strokePaint)
                }
                Mode.SINGLE_REGION -> {
                    val color = if (singleTarget == "drop_region") dropColor else barColor
                    drawBox(canvas, boxA, w, h, color, targetLabel(singleTarget), true)
                }
                Mode.DUAL_REGIONS -> {
                    if (activeDual == 0) {
                        drawBox(canvas, boxB, w, h, dropColor, "Drop", false)
                        drawBox(canvas, boxA, w, h, barColor, "Fishing bar", true)
                    } else {
                        drawBox(canvas, boxA, w, h, barColor, "Fishing bar", false)
                        drawBox(canvas, boxB, w, h, dropColor, "Drop", true)
                    }
                }
            }
        }

        private fun drawBox(canvas: Canvas, r: RectF, w: Float, h: Float, color: Int, label: String, active: Boolean) {
            val l = r.left * w
            val t = r.top * h
            val ri = r.right * w
            val b = r.bottom * h
            val alpha = if (active) 255 else 135

            fillPaint.color = Color.argb(if (active) 26 else 14, Color.red(color), Color.green(color), Color.blue(color))
            canvas.drawRect(l, t, ri, b, fillPaint)

            strokePaint.color = Color.argb(alpha, Color.red(color), Color.green(color), Color.blue(color))
            strokePaint.strokeWidth = dp(if (active) 2.5f else 1.5f).toFloat()
            canvas.drawRect(l, t, ri, b, strokePaint)

            val pad = dp(5f).toFloat()
            val tw = labelPaint.measureText(label)
            val th = labelPaint.fontMetrics.let { it.descent - it.ascent }
            val ly = (t - dp(4f)).coerceAtLeast(th + pad)
            fillPaint.color = Color.argb(alpha, Color.red(color), Color.green(color), Color.blue(color))
            canvas.drawRect(l, ly - th - pad * 0.5f, l + tw + pad * 2f, ly + pad * 0.5f, fillPaint)
            canvas.drawText(label, l + pad, ly - labelPaint.fontMetrics.descent * 0.5f, labelPaint)

            if (active) {
                fillPaint.color = Color.WHITE
                strokePaint.color = color
                strokePaint.strokeWidth = dp(1.5f).toFloat()
                val corners = arrayOf(l to t, ri to t, l to b, ri to b)
                for ((cx, cy) in corners) {
                    canvas.drawCircle(cx, cy, drawHandleSize, fillPaint)
                    canvas.drawCircle(cx, cy, drawHandleSize, strokePaint)
                }
            }
        }

        private fun activeBox(): RectF = if (mode == Mode.DUAL_REGIONS && activeDual == 1) boxB else boxA

        private fun hitTest(r: RectF, x: Float, y: Float, w: Float, h: Float): DragKind {
            val l = r.left * w
            val t = r.top * h
            val ri = r.right * w
            val b = r.bottom * h
            return when {
                hypot(x - l, y - t) <= handleRadius -> DragKind.RESIZE_NW
                hypot(x - ri, y - t) <= handleRadius -> DragKind.RESIZE_NE
                hypot(x - l, y - b) <= handleRadius -> DragKind.RESIZE_SW
                hypot(x - ri, y - b) <= handleRadius -> DragKind.RESIZE_SE
                x in l..ri && y in t..b -> DragKind.MOVE
                else -> DragKind.NONE
            }
        }

        @SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(ev: MotionEvent): Boolean {
            val w = width.toFloat().coerceAtLeast(1f)
            val h = height.toFloat().coerceAtLeast(1f)
            val x = ev.x
            val y = ev.y

            when (ev.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    if (mode == Mode.SINGLE_POINT) {
                        pointX = (x / w).coerceIn(0f, 1f)
                        pointY = (y / h).coerceIn(0f, 1f)
                        dragKind = DragKind.MOVE
                        invalidate()
                        return true
                    }
                    if (mode == Mode.DUAL_REGIONS) {
                        val primary = activeBox()
                        val other = if (activeDual == 0) boxB else boxA
                        val hitPrimary = hitTest(primary, x, y, w, h)
                        if (hitPrimary != DragKind.NONE) {
                            dragKind = hitPrimary
                            startBox.set(primary)
                        } else {
                            val hitOther = hitTest(other, x, y, w, h)
                            if (hitOther != DragKind.NONE) {
                                activeDual = if (activeDual == 0) 1 else 0
                                refreshChips()
                                dragKind = hitOther
                                startBox.set(other)
                            } else {
                                dragKind = DragKind.NONE
                                return false
                            }
                        }
                    } else {
                        val hit = hitTest(boxA, x, y, w, h)
                        if (hit != DragKind.NONE) {
                            dragKind = hit
                            startBox.set(boxA)
                        } else {
                            dragKind = DragKind.DRAW
                            val nx = (x / w).coerceIn(0f, 1f)
                            val ny = (y / h).coerceIn(0f, 1f)
                            boxA.set(nx, ny, nx, ny)
                            startBox.set(boxA)
                        }
                    }
                    startX = x
                    startY = y
                    invalidate()
                    return true
                }
                MotionEvent.ACTION_MOVE -> {
                    if (mode == Mode.SINGLE_POINT) {
                        pointX = (x / w).coerceIn(0f, 1f)
                        pointY = (y / h).coerceIn(0f, 1f)
                        invalidate()
                        return true
                    }
                    val target = activeBox()
                    val dx = (x - startX) / w
                    val dy = (y - startY) / h
                    when (dragKind) {
                        DragKind.MOVE -> {
                            val bw = startBox.width()
                            val bh = startBox.height()
                            val nl = (startBox.left + dx).coerceIn(0f, 1f - bw)
                            val nt = (startBox.top + dy).coerceIn(0f, 1f - bh)
                            target.set(nl, nt, nl + bw, nt + bh)
                        }
                        DragKind.DRAW -> {
                            val sx = startBox.left
                            val sy = startBox.top
                            val cx = (x / w).coerceIn(0f, 1f)
                            val cy = (y / h).coerceIn(0f, 1f)
                            target.set(min(sx, cx), min(sy, cy), max(sx, cx), max(sy, cy))
                        }
                        DragKind.RESIZE_NW -> {
                            target.set(
                                min(startBox.right - 0.02f, (startBox.left + dx).coerceAtLeast(0f)),
                                min(startBox.bottom - 0.02f, (startBox.top + dy).coerceAtLeast(0f)),
                                startBox.right,
                                startBox.bottom
                            )
                        }
                        DragKind.RESIZE_NE -> {
                            target.set(
                                startBox.left,
                                min(startBox.bottom - 0.02f, (startBox.top + dy).coerceAtLeast(0f)),
                                max(startBox.left + 0.02f, (startBox.right + dx).coerceAtMost(1f)),
                                startBox.bottom
                            )
                        }
                        DragKind.RESIZE_SW -> {
                            target.set(
                                min(startBox.right - 0.02f, (startBox.left + dx).coerceAtLeast(0f)),
                                startBox.top,
                                startBox.right,
                                max(startBox.top + 0.02f, (startBox.bottom + dy).coerceAtMost(1f))
                            )
                        }
                        DragKind.RESIZE_SE -> {
                            target.set(
                                startBox.left,
                                startBox.top,
                                max(startBox.left + 0.02f, (startBox.right + dx).coerceAtMost(1f)),
                                max(startBox.top + 0.02f, (startBox.bottom + dy).coerceAtMost(1f))
                            )
                        }
                        DragKind.NONE -> return false
                    }
                    if (abs(target.width()) < 0.01f && dragKind != DragKind.DRAW) {
                        clampBox(target)
                    }
                    invalidate()
                    return true
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    if (dragKind == DragKind.DRAW) {
                        clampBox(activeBox())
                    }
                    dragKind = DragKind.NONE
                    invalidate()
                    return true
                }
            }
            return false
        }
    }
}
