package com.spizganed.quickbuds.protocol

import org.junit.Assert.assertEquals
import org.junit.Test

/** The core reads the `0x8100` bit table (`core/tests/bitmap_table.rs`). This checks the product id text. */
class CapabilitiesTest {
    @Test fun productIdFoldsTheColourRanges() {
        for ((id, text) in listOf(0x100100 to "060414", 0x100102 to "060414", 0x100200 to "060814",
            0x108100 to "068414", 0x108202 to "068814", 0x065414 to "065414")) {
            val p = byteArrayOf(0, (id and 0xFF).toByte(), ((id shr 8) and 0xFF).toByte(), ((id shr 16) and 0xFF).toByte())
            assertEquals(text, Capabilities.productId(p))
        }
    }
}
