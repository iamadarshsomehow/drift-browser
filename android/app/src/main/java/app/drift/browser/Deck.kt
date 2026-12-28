package app.drift.browser

import android.content.Context
import android.graphics.Rect
import android.view.View
import android.view.ViewGroup

/** Where the pages lie: one with all the room, or two with a divider between them. */
class Deck(c: Context) : ViewGroup(c) {
    /** 0 is the whole deck, 1 and 2 its parts, 3 the divider. */
    class Slot(var at: Int) : LayoutParams(MATCH_PARENT, MATCH_PARENT)

    var split = false
    /** Beside each other, not above. */
    var across = false
    var ratio = 0.5f
    // Every finger goes to the page the first one is on, which is the one whose address is shown.
    init { isMotionEventSplittingEnabled = false }
    /** A screen reader came to one of the pages. */
    var visited: (View) -> Unit = {}
    override fun onRequestSendAccessibilityEvent(child: View, event: android.view.accessibility.AccessibilityEvent): Boolean {
        if (split && event.eventType in listOf(android.view.accessibility.AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED, android.view.accessibility.AccessibilityEvent.TYPE_VIEW_CLICKED)) visited(child)
        return super.onRequestSendAccessibilityEvent(child, event)
    }

    private val density = c.resources.displayMetrics.density
    private fun dp(n: Int) = Math.round(n * density)

    fun slot(v: View, at: Int) { (v.layoutParams as Slot).at = at }

    /** Which part a point is in; 3 is the divider, whose handle reaches a little into both. */
    fun at(x: Float, y: Float): Int {
        if (!split || x < 0 || y < 0 || x >= width || y >= height) return 0
        return listOf(3, 1, 2).firstOrNull { rect(it, width, height).contains(x.toInt(), y.toInt()) } ?: 0
    }

    private fun rect(at: Int, w: Int, h: Int): Rect {
        val long = if (across) w else h
        val gap = dp(8)
        val cut = Math.round((long - gap) * ratio)
        val reach = dp(8)
        val (from, to) = when (if (split) at else 0) { 1 -> 0 to cut; 2 -> cut + gap to long; 3 -> cut - reach to cut + gap + reach; else -> 0 to long }
        return if (across) Rect(from, 0, to, h) else Rect(0, from, w, to)
    }

    override fun onMeasure(wide: Int, high: Int) {
        val w = MeasureSpec.getSize(wide); val h = MeasureSpec.getSize(high)
        setMeasuredDimension(w, h)
        for (i in 0 until childCount) getChildAt(i).let { v ->
            val slot = (v.layoutParams as Slot).at
            if (slot == 3) v.visibility = if (split) VISIBLE else GONE
            val r = rect(slot, w, h)
            v.measure(MeasureSpec.makeMeasureSpec(r.width(), MeasureSpec.EXACTLY), MeasureSpec.makeMeasureSpec(r.height(), MeasureSpec.EXACTLY))
        }
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        for (i in 0 until childCount) getChildAt(i).let { v ->
            val slot = (v.layoutParams as Slot).at
            val at = rect(slot, r - l, b - t)
            v.layout(at.left, at.top, at.right, at.bottom)
        }
    }
}
