package com.spizganed.quickbuds.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The tour step of a feature ([ModelTest.step]) and its log line. */
class ModelTestTourTest {

    @Test fun everyFeatureHasAStep() {
        assertTrue(ModelTest.FEATURES.all { ModelTest.step(it.key) != null })
    }

    @Test fun aStepLineHasOneFormat() {
        assertEquals("MODEL TEST: step anc start", ModelTest.stepLine("anc", end = false))
        assertEquals("MODEL TEST: step anc end", ModelTest.stepLine("anc", end = true))
    }

    @Test fun theTestReadsOnlyTheLogSinceItsStart() {
        val log = "1  RX: AA\n2  MODEL TEST: start, A\n3  RX: BB\n4  MODEL TEST: start, B\n5  TX: CC\n"
        assertEquals("MODEL TEST: start, B\n5  TX: CC\n", ModelTest.sinceStart(log))
        assertEquals("1  RX: AA\n", ModelTest.sinceStart("1  RX: AA\n"))
    }
}
