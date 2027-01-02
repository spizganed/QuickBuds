package com.spizganed.quickbuds.protocol

import org.json.JSONArray
import org.json.JSONObject

/**
 * How a write step and the restore of the earbuds test run: the core's engine (`core/src/modeltest.rs`), the same one as on
 * the desktop. The app gives it a look at the buds, and does what comes back. Main thread only.
 */
class TestEngine private constructor(private var handle: Long) {

    /** What to do next: [name] is `wait`, `write`, `forget`, `inner`, `back`, `done` or `lost`. */
    class Act(private val json: JSONObject) {
        val name: String get() = json.optString("do")
        val value: Any get() = json.get("value")
        val key: String get() = json.optString("key")
        val result: String get() = json.optString("result")
        val why: String get() = json.optString("why")
        /** The buds refused the change of a step. */
        val refused: Boolean get() = json.optBoolean("refused")
        /** A restore: the settings it wrote, and the one the next look is about (null: none left). */
        val keys: List<String> get() = json.optJSONArray("keys")?.let { a -> List(a.length()) { a.getString(it) } }.orEmpty()
        val next: String? get() = if (json.isNull("next")) null else json.optString("next")
    }

    /** [reads]: the count of the buds' reports, for a value that shows a write at once; null for the others. */
    fun look(now: Long, linked: Boolean, value: Any?, reads: Int?, busy: Boolean, refusals: Int = 0, unconfirmed: Int = 0): Act =
        act(JSONObject().put("now", now).put("linked", linked).put("value", value).put("reads", reads).put("busy", busy)
            .put("refusals", refusals).put("unconfirmed", unconfirmed))

    /** The app cannot write the setting of a restore: it stays saved. */
    fun skip(now: Long): Act = act(JSONObject().put("now", now).put("skip", true))

    private fun act(look: JSONObject) = Act(nativeLook(handle, look.toString())?.let { JSONObject(it) } ?: JSONObject().put("do", "lost"))

    fun close() {
        val h = handle
        handle = 0L
        nativeFree(h)
    }

    companion object {
        /** A write step. Null: no other option to write. */
        fun step(original: Any, current: Any?, options: List<Any>, restarts: Boolean, inner: Boolean): TestEngine? =
            engine(JSONObject().put("original", original).put("current", current).put("options", JSONArray(options))
                .put("restarts", restarts).put("inner", inner))

        /** The restore of [saved] values, by key. */
        fun restore(saved: Map<String, Any>): TestEngine? = engine(JSONObject().put("saved", JSONObject(saved)))

        private fun engine(json: JSONObject): TestEngine? =
            if (!RustDriver.libraryLoaded) null else nativeNew(json.toString()).takeIf { it != 0L }?.let { TestEngine(it) }

        @JvmStatic private external fun nativeNew(json: String): Long
        @JvmStatic private external fun nativeLook(h: Long, json: String): String?
        @JvmStatic private external fun nativeFree(h: Long)
    }
}
