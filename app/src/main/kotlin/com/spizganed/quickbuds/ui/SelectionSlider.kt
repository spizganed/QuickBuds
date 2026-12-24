package com.spizganed.quickbuds.ui

import android.view.View

/**
 * The selected row of a list whose rows may sit in several cards: [moveTo] fades the old row's fill out and the new one's in
 * ([SettingRowFactory.select], which paints behind the text). Call it after a rebuild of the rows too.
 */
class SelectionSlider {
    private var row: View? = null

    /** Marks [row] (null: none). The first one is just there; later ones fade. */
    fun moveTo(row: View?) {
        val from = this.row
        if (row === from) return
        this.row = row
        from?.let { SettingRowFactory.select(it, false) }
        row?.let { SettingRowFactory.select(it, true, animate = from != null) }
    }
}
