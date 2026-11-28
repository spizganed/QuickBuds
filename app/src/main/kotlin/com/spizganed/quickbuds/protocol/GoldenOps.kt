package com.spizganed.quickbuds.protocol

import org.json.JSONArray
import org.json.JSONObject

/**
 * The Golden Sound steps of the core's `golden` command (`core-jni` `golden_op`). The core builds each frame
 * (OPPO-PROTOCOL.md section 20). A uid is an unsigned 32-bit number on the wire.
 */
object GoldenOps {
    private fun op(name: String) = JSONObject().put("op", name)
    private fun id(uid: Int) = uid.toLong() and 0xFFFF_FFFFL
    private fun hex(b: ByteArray) = b.joinToString("") { "%02X".format(it.toInt() and 0xFF) }

    /** The record and the ear-scan data on the buds (`0x0115`, `0x011E`). */
    fun readActive(): JSONObject = op("readActive")
    /** Ear scan start or stop; the result comes as event `0x0E`. */
    fun earScan(on: Boolean, uid: Int): JSONObject = op("earScan").put("on", on).put("id", id(uid))
    fun hearingTest(on: Boolean): JSONObject = op("hearingTest").put("on", on)
    /** A tone on one bud: side 1 left, 2 right; freq 1..6. The core stops the last tone first, as HeyMelody does. */
    fun tone(side: Int, freq: Int, value: Int): JSONObject = op("tone").put("side", side).put("freq", freq).put("value", value)
    fun toneStop(): JSONObject = op("toneStop")
    /** The filters of a result; the `0x8116` reply carries the enhance type. */
    fun filter(uid: Int, values: IntArray): JSONObject = op("filter").put("id", id(uid)).put("values", JSONArray(values.toList()))
    /** The ear-scan filters of a record (the graph only). */
    fun scanFilter(uid: Int, scan: ByteArray): JSONObject = op("scanFilter").put("id", id(uid)).put("scan", hex(scan))
    /** Applies a record: the description id ([descId] 0 for none), the record, the ear scan, then the switch on. */
    fun apply(uid: Int, name: String, values: IntArray, scan: ByteArray, descId: Int): JSONObject =
        op("apply").put("id", id(uid)).put("name", name).put("values", JSONArray(values.toList())).put("scan", hex(scan)).put("desc", descId)
}
