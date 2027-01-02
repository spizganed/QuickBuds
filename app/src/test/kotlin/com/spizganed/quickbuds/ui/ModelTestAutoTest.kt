package com.spizganed.quickbuds.ui

import com.spizganed.quickbuds.ui.ModelTestAuto.Kind
import com.spizganed.quickbuds.ui.ModelTestAuto.Outcome
import com.spizganed.quickbuds.ui.ModelTestAuto.Result
import com.spizganed.quickbuds.ui.ModelTestAuto.Spec
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The rules of the automatic test ([ModelTestAuto]). desktop-tauri/src/modeltest.rs tests the same rules. */
class ModelTestAutoTest {

    @Test fun theBudsRestartAfterTheOtherSettingsAndThePersonComesLast() {
        val plan = ModelTestAuto.plan(listOf(
            Spec("case", Kind.PERSON, ""), Spec("find", Kind.PERSON, ""), Spec("wear_out", Kind.PERSON, ""), Spec("hearing_test", Kind.PERSON, ""), Spec("wear_in", Kind.PERSON, ""),
            Spec("hires", Kind.WRITE, ""), Spec("sw_09", Kind.WRITE, ""), Spec("gesture_1_3", Kind.WRITE, ""),
            Spec("anc", Kind.WRITE, ""), Spec("battery", Kind.READ, ""), Spec("golden", Kind.WRITE, ""),
        )).map { it.key }
        assertEquals(listOf("battery", "anc", "gesture_1_3", "golden", "sw_09", "hires", "wear_in", "hearing_test", "wear_out", "find", "case"), plan)
    }

    @Test fun theWearReportEndsAStepThatMovesTheBuds() {
        assertTrue(ModelTestAuto.moved("wear_in", 3, 7))
        assertTrue(!ModelTestAuto.moved("wear_in", 3, 1))
        assertTrue(ModelTestAuto.moved("wear_out", 3, 1))
        assertTrue(!ModelTestAuto.moved("wear_out", 3, -1))
        assertTrue(ModelTestAuto.moved("case", 4, 3))
    }

    @Test fun aStepWithThePersonMarksWorks() {
        val ok = Result(ModelTestAuto.WORKS)
        assertEquals(ModelTest.WORKS to "", ModelTestAuto.mark("golden", mapOf("golden" to ok, "hearing_test" to ok)))
        assertEquals(ModelTest.SETTING to "", ModelTestAuto.mark("golden", mapOf("golden" to ok, "hearing_test" to Result(ModelTestAuto.SKIPPED))))
        assertEquals(ModelTest.BROKEN, ModelTestAuto.mark("find", mapOf("find" to Result(ModelTestAuto.BROKEN, "x")))?.first)
    }

    @Test fun theNewValueComesFromTheOptionsAndDiffers() {
        assertEquals("Off", ModelTestAuto.pick(listOf("Off", "Transparency"), "Transparency"))
        assertEquals("Transparency", ModelTestAuto.pick(listOf("Off", "Transparency"), "Off"))
        assertEquals(1, ModelTestAuto.pick(listOf(0, 1), 0))
        // A custom EQ preset is not in the list: the first built-in one is the change, the custom one the restore.
        assertEquals(0, ModelTestAuto.pick(listOf(0, 1, 2), 100))
        assertNull(ModelTestAuto.pick(listOf(0, 1), null))
        assertNull(ModelTestAuto.pick(listOf(0), 0))
    }

    @Test fun anOutcomeSaysWhyAWriteFailed() {
        assertEquals(Outcome(true), ModelTestAuto.outcome(1, 0, 1, refused = false))
        assertEquals("refused", ModelTestAuto.outcome(1, 0, 0, refused = true).why)
        assertEquals("refused", ModelTestAuto.outcome("ANC-Medium", "Off", "Off", refused = true).why)
        assertEquals("read back 2, wanted 1", ModelTestAuto.outcome(1, 0, 2, refused = false).why)
        assertEquals("no confirmed reply in 10 s", ModelTestAuto.outcome(1, 0, 0, refused = false).why)
        assertEquals("no confirmed reply in 10 s", ModelTestAuto.outcome(1, 0, null, refused = false).why)
    }

    @Test fun aWriteWorksOnlyWhenTheChangeAndTheRestoreConfirm() {
        assertEquals(Result(ModelTestAuto.WORKS), ModelTestAuto.result(Outcome(true), Outcome(true)))
        assertEquals(Result(ModelTestAuto.BROKEN, "change: refused"), ModelTestAuto.result(Outcome(false, "refused"), Outcome(true)))
        assertEquals(Result(ModelTestAuto.BROKEN, "restore: x"), ModelTestAuto.result(Outcome(true), Outcome(false, "x")))
        assertEquals(Result(ModelTestAuto.BROKEN, "restore: not sent"), ModelTestAuto.result(Outcome(true), null))
    }

    @Test fun aReadWorksWhenAValueArrived() {
        assertEquals(ModelTestAuto.WORKS, ModelTestAuto.read("1.0.2").result)
        assertEquals(Result(ModelTestAuto.BROKEN, "no value"), ModelTestAuto.read(null))
    }

    @Test fun highQualityAudioGoesBackFirstWhenOffAndLastWhenOn() {
        assertEquals(listOf("hires", "anc", "spatial"), ModelTestAuto.restoreOrder(mapOf("spatial" to 1, "hires" to 0, "anc" to "Off")))
        assertEquals(listOf("anc", "spatial", "hires"), ModelTestAuto.restoreOrder(mapOf("hires" to 1, "spatial" to 0, "anc" to "Off")))
    }

    @Test fun theHearingProfileGoesBackBeforeItsSwitch() {
        assertEquals(listOf(ModelTestAuto.PROFILE, "golden"), ModelTestAuto.restoreOrder(mapOf("golden" to 0, ModelTestAuto.PROFILE to 7)))
    }

    @Test fun anAutomaticResultNeverSaysWorks() {
        val r = mapOf(
            "anc" to Result(ModelTestAuto.WORKS), "eq" to Result(ModelTestAuto.BROKEN, "change: refused"),
            "sw_04" to Result(ModelTestAuto.WORKS), "wearReport" to Result(ModelTestAuto.SKIPPED, "these earbuds sent none"),
            "game" to Result(ModelTestAuto.SKIPPED, "one option only"), "gesture_2_3" to Result(ModelTestAuto.WORKS),
        )
        assertEquals(ModelTest.SETTING to "", ModelTestAuto.mark("anc", r))
        assertEquals(ModelTest.BROKEN to "change: refused", ModelTestAuto.mark("eq", r))
        assertEquals(ModelTest.SETTING to "", ModelTestAuto.mark("wear", r))
        assertEquals(ModelTest.SETTING to "", ModelTestAuto.mark("gestures", r))
        assertNull(ModelTestAuto.mark("game", r))
        assertNull(ModelTestAuto.mark("find", r))
    }

    @Test fun everyFeatureHasAMarkAfterTheTest() {
        val s = ModelTest.State("x", emptyMap(), mutableMapOf("find" to ModelTest.WORKS), mutableMapOf())
        s.auto += ModelTest.AutoEntry("anc", "", "", ModelTestAuto.WORKS, "", 0)
        s.auto += ModelTest.AutoEntry("eq", "", "", ModelTestAuto.BROKEN, "change: refused", 0)
        s.markFromAuto(ModelTest.FEATURES)
        assertTrue(ModelTest.complete(s, ModelTest.FEATURES))
        assertEquals(listOf(ModelTest.SETTING, ModelTest.BROKEN, ModelTest.SKIP, ModelTest.WORKS),
            listOf("anc", "eq", "game", "find").map { s.marks[it] })
    }

    @Test fun theAutoObjectHasOneEntryPerStepAndTheRestore() {
        val o = ModelTestAuto.json(mapOf("anc" to Result(ModelTestAuto.WORKS), "eq" to Result(ModelTestAuto.BROKEN, "change: refused")),
            Result(ModelTestAuto.WORKS), listOf("eq"))
        assertEquals(setOf("anc", "eq", "restore"), o.keys().asSequence().toSet())
        assertEquals("works", o.getJSONObject("anc").getString("result"))
        assertEquals("change: refused", o.getJSONObject("eq").getString("why"))
        assertEquals("eq", o.getJSONObject("restore").getJSONArray("restored").getString(0))
    }

    @Test fun theJsonLineCarriesAutoOnlyWhenGiven() {
        fun line(auto: JSONObject?) = JSONObject(ModelTest.jsonLine("065414", "OnePlus Buds 4", "1", emptySet(), emptyMap(),
            listOf("anc"), setOf("anc"), emptyMap(), emptySet(), auto).removePrefix(ModelTest.JSON_PREFIX))
        assertTrue(!line(null).has("auto"))
        val auto = ModelTestAuto.json(mapOf("anc" to Result(ModelTestAuto.WORKS)), Result(ModelTestAuto.WORKS), emptyList())
        assertEquals("works", line(auto).getJSONObject("auto").getJSONObject("anc").getString("result"))
    }

    @Test fun theEqSlotsFollowTheModelListAndTheFirmware() {
        val model = JSONObject("""{"eqPresets":[{"mode":11,"slot":0,"order":2},{"mode":12,"slot":2,"order":1}],
            "eqPresetsByFirmware":[{"mode":13,"slot":5,"minFirmware":200}]}""")
        assertEquals(listOf(2, 0), ModelTestAuto.eqSlots(model, "100.100.1"))
        assertEquals(listOf(5, 2, 0), ModelTestAuto.eqSlots(model, "201.205.1"))
        assertEquals(emptyList<Int>(), ModelTestAuto.eqSlots(null, null))
    }

    @Test fun theDescriptionLineNamesEachStep() {
        val specs = listOf(Spec("anc", Kind.WRITE, "Noise control"), Spec("eq", Kind.WRITE, "Equalizer"))
        val line = ModelTestAuto.line(specs, mapOf("anc" to Result("works"), "eq" to Result("broken", "change: refused")), Result("works"))
        assertEquals("Automatic test: Noise control works, Equalizer broken (change: refused), restore works", line)
    }

    @Test fun aClockShowsMinutesAndSeconds() {
        assertEquals("0:04", ModelTestAuto.clock(4_200))
        assertEquals("2:05", ModelTestAuto.clock(125_000))
    }
}
