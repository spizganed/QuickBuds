package com.spizganed.quickbuds.ui

import android.content.Context
import android.util.AttributeSet
import android.widget.LinearLayout

/**
 * A column that is dimmed or faded as a whole. With overlapping rendering off, alpha is applied per child draw
 * and no offscreen layer is made. A tall column (the home feature list) as a layer fails on small GPUs:
 * "Unable to create layer for LinearLayout".
 */
class FlatLinearLayout @JvmOverloads constructor(c: Context, a: AttributeSet? = null) : LinearLayout(c, a) {
    override fun hasOverlappingRendering() = false
}
