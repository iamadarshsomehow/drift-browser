package app.drift.browser

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Shader
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.PaintDrawable
import android.graphics.drawable.RippleDrawable
import android.graphics.drawable.ShapeDrawable
import android.graphics.drawable.shapes.RectShape
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

/** Search's greys (Design.swift). Muted is a little darker in light, where it has to be read on a phone in the sun. */
class Palette(val dark: Boolean) {
    private fun grey(light: Double, dim: Double) = Math.round((if (dark) dim else light) * 255).toInt().let { Color.rgb(it, it, it) }
    val ground = grey(1.0, 0.11)
    val ink = grey(0.09, 0.93)
    val muted = grey(0.42, 0.64)
    val faint = grey(0.83, 0.32)
    val hairline = grey(0.91, 0.20)
    val wash = grey(0.925, 0.175)
    val frame = grey(0.955, 0.075)
    val press = if (dark) 0x22FFFFFF else 0x14000000
    val unsafe = if (dark) 0xFFFABF24.toInt() else 0xFFA84E09.toInt()
    val line = if (dark) 0xFF4DB8FF.toInt() else 0xFF007ACC.toInt()
}

class Ui(val c: Context) {
    val p = Palette(c.resources.configuration.night())
    private val density = c.resources.displayMetrics.density
    fun dp(n: Int) = Math.round(n * density)

    fun round(color: Int, radius: Int, edge: Int = 0) = GradientDrawable().apply {
        setColor(color); cornerRadius = dp(radius).toFloat(); if (edge != 0) setStroke(dp(1), edge)
    }

    /** Answers a finger with Search's hover grey. */
    fun touch(v: View, radius: Int, ground: Drawable? = null) {
        v.background = RippleDrawable(ColorStateList.valueOf(p.press), ground, round(Color.WHITE, radius))
        v.isClickable = true
    }

    /** Lets no tap through to what lies under it, without lighting up when a keyboard is used. */
    fun block(v: View) { v.isClickable = true; v.isFocusable = false }

    fun text(words: CharSequence, size: Float = 16f, color: Int = p.ink, lines: Int = 1, medium: Boolean = false) = TextView(c).apply {
        text = words; textSize = size; setTextColor(color)
        if (lines > 0) { maxLines = lines; ellipsize = TextUtils.TruncateAt.END; if (lines == 1) isSingleLine = true }
        if (medium) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        gravity = Gravity.CENTER_VERTICAL
    }

    fun icon(image: Int, says: String, color: Int = p.ink, click: () -> Unit) = ImageView(c).apply {
        setImageResource(image); imageTintList = ColorStateList.valueOf(color); scaleType = ImageView.ScaleType.CENTER
        contentDescription = says; tooltipText = says
        touch(this, 24); setOnClickListener { click() }
        layoutParams = LinearLayout.LayoutParams(dp(48), dp(48))
    }

    fun button(words: String, strong: Boolean = false, click: () -> Unit) = text(words, 15f, if (strong) p.ground else p.ink, medium = true).apply {
        gravity = Gravity.CENTER; minHeight = dp(48); setPadding(dp(18), 0, dp(18), 0)
        touch(this, 24, round(if (strong) p.ink else p.wash, 24)); setOnClickListener { click() }
        accessibilityDelegate = asButton
    }

    val asButton = object : View.AccessibilityDelegate() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: android.view.accessibility.AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(host, info); info.className = "android.widget.Button"
        }
    }

    fun column(vararg views: View) = LinearLayout(c).apply { orientation = LinearLayout.VERTICAL; views.forEach { addView(it) } }
    fun row(vararg views: View) = LinearLayout(c).apply { gravity = Gravity.CENTER_VERTICAL; views.forEach { addView(it) } }
    fun wide(weight: Float = 0f, height: Int = WRAP_CONTENT) = LinearLayout.LayoutParams(MATCH_PARENT, height, weight)
    fun rest() = LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f)
    fun fill() = FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT)

    /** The blank tab's background. A dark screen takes the same colours down. */
    fun wall(prefs: Prefs): Drawable {
        if (prefs.text("home.theme") == "off") return ColorDrawable(p.ground)
        val t = try { JSONObject(prefs.text("home.tuning")) } catch (_: Exception) { JSONObject() }
        fun pen(key: String, other: String): Int {
            val c = try { Color.parseColor(t.optString(key, other)) } catch (_: Exception) { Color.parseColor(other) }
            val k = if (p.dark) 0.42f else 1f
            return Color.rgb((Color.red(c) * k).toInt(), (Color.green(c) * k).toInt(), (Color.blue(c) * k).toInt())
        }
        if (prefs.text("home.theme") == "solid") return ColorDrawable(pen("solid", "#E8DFD0"))
        // Measured clockwise from the right. The colours end where the corners do.
        val way = Math.toRadians(t.optDouble("angle", 150.0))
        val colours = intArrayOf(pen("gradientA", "#E9B8A0"), pen("gradientB", "#8E86B8"))
        return PaintDrawable().apply {
            shape = RectShape()
            paint.isDither = true
            shaderFactory = object : ShapeDrawable.ShaderFactory() {
                override fun resize(w: Int, h: Int): Shader {
                    val x = Math.cos(way).toFloat(); val y = Math.sin(way).toFloat()
                    val far = (Math.abs(x) * w + Math.abs(y) * h) / 2
                    return LinearGradient(w / 2f - x * far, h / 2f - y * far, w / 2f + x * far, h / 2f + y * far, colours, null, Shader.TileMode.CLAMP)
                }
            }
        }
    }

    companion object {
        /** Name, two colours and an angle, as on Windows. */
        val WALLS = listOf(Wall("Dusk", "#E9B8A0", "#8E86B8", 150), Wall("Sea", "#BFE0DC", "#5E8FA8", 160), Wall("Peach", "#FBE0C8", "#F0A58F", 135), Wall("Mint", "#DDF0DC", "#8FC7AA", 140), Wall("Mono", "#F1EFEB", "#B9B5AE", 90))
    }

    class Wall(val name: String, private val a: String, private val b: String, private val angle: Int) {
        val tuning get() = JSONObject().put("gradientA", a).put("gradientB", b).put("angle", angle).toString()
        fun of(json: String) = try { JSONObject(json).let { it.optString("gradientA") == a && it.optString("gradientB") == b } } catch (_: Exception) { false }
    }
}

fun android.content.res.Configuration.night() = uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK == android.content.res.Configuration.UI_MODE_NIGHT_YES

