package com.spizganed.quickbuds.ui

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PaletteTest {
    private fun stored(vararg c: Long) = Palette.fromJson(JSONObject().put("id", "c1").put("name", "Custom 1").put("background", c[0].toInt())
        .put("card", c[1].toInt()).put("accent", c[2].toInt()).put("text", c[3].toInt()).put("textSecondary", c[4].toInt()).put("outline", c[5].toInt()))

    @Test fun aPresetMadeInGlassGetsSolidColours() {
        // Glass in light mode, then in dark mode (ThemeRes.glassify).
        val light = stored(0x00000000, 0x66FFFFFF, 0xFFFF8AFF, 0xFF14152B, 0xB314152B, 0x2914152B)
        assertTrue(light.tokens.all { it ushr 24 == 0xFF })
        assertEquals(0xFFECECF0.toInt(), light.background)
        assertEquals(0xFFFF8AFF.toInt(), light.accent)
        val dark = stored(0x00000000, 0x1AFFFFFF, 0xFFFF8AFF, 0xFFFFFFFF, 0xB8FFFFFF, 0x59FFFFFF)
        assertTrue(dark.tokens.all { it ushr 24 == 0xFF })
        assertEquals(0xFF121214.toInt(), dark.background)
    }

    @Test fun aSolidPresetStaysAsItIs() {
        val c = longArrayOf(0xFF102030, 0xFF203040, 0xFFFF0000, 0xFFFFFFFF, 0xFFA0A0A0, 0xFF303030)
        assertEquals(c.map { it.toInt() }, stored(*c).tokens.toList())
    }
}
