package com.spizganed.quickbuds.protocol;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;

/** Also runnable directly on a JVM without the Android toolchain. */
public final class SoundChecks {
    private static void check(boolean valid) {
        if (!valid) throw new AssertionError();
    }

    private static void near(double expected, double actual) {
        if (!(Math.abs(expected - actual) < 1e-8)) throw new AssertionError(expected + " != " + actual);
    }

    private static MeasuredResponse trace(String data) throws IOException {
        return MeasuredResponse.read(new ByteArrayInputStream(data.getBytes(StandardCharsets.UTF_8)));
    }

    public static void filters() throws IOException {
        float[] boost = {1, 0, 0, 2, 0, 0};
        float[] delayedCut = {1, 0, 0, 0, 0.5f, 0};
        FilterResponse.Ear ear = new FilterResponse.Ear(boost, delayedCut, 48000, true);
        FilterResponse.Ear waiting = new FilterResponse.Ear(boost, null, 0, true);
        boost[3] = 0;
        near(6.020599913, ear.hearing(12000).db);
        near(0, ear.total(12000).db);
        near(-90, ear.total(12000).degrees);
        near(1000.0 / 48000, ear.total(12000).ms);
        check(waiting.total(100) == null);
        check(FilterResponse.at(boost, 44100, 20) == null);
        check(FilterResponse.at(delayedCut, 40000, 20000) == null);
        check(FilterResponse.at(new float[]{1,0,0,1,Float.NaN,0}, 44100, 250) == null);
        StringWriter csv = new StringWriter();
        FilterResponse.writeCsv(csv, ear, waiting);
        String[] lines = csv.toString().split("\n");
        check(lines.length == 19982);
        check(lines[1].startsWith("20,") && lines[19981].startsWith("20000,"));
        for (String line : lines) check(line.split(",", -1).length == 12);
        check(lines[1].endsWith(",,,,,"));
    }

    public static void measurements() throws IOException {
        MeasuredResponse a = trace("\ufeff* REW\r\n15 70 0\n80 74 179\n1000.25 78.25 -175\n");
        MeasuredResponse b = trace("Hz,dB,deg\n80,76,-179\n1000.25,77,175");
        check(a.matches(b) && a.size() == 2);
        check(a.nearest(20) == 0 && a.nearest(999) == 1 && a.nearest(20000) == 1);
        near(2, a.delta(b, 0).db);
        near(2, a.delta(b, 0).degrees);
        near(-1.25, a.delta(b, 1).db);
        near(-10, a.delta(b, 1).degrees);
        check(a.delta(trace("80 70 0\n1000.25 78 0"), 0).degrees == null);
        check(a.delta(trace("80 70\n1000.25 78"), 0).degrees == null);
        StringWriter csv = new StringWriter();
        a.writeCsv(csv, b);
        check(csv.toString().contains("1000.25,78.25,77.0,-1.25,-10.0"));
        MeasuredResponse shifted = trace("80 70\n1000 78");
        check(!a.matches(shifted));
        try {
            a.writeCsv(new StringWriter(), shifted);
            throw new AssertionError();
        } catch (IOException expected) { }
        for (String bad : new String[]{"", "80 70", "80 70\n80 75", "100 80\n80 90", "80 NaN\n100 70",
                "80 70\n100 80 Infinity", "80 70 0 0\n100 70", "80 78\n100,invalid"}) {
            try {
                trace(bad);
                throw new AssertionError(bad);
            } catch (IOException expected) { }
        }
    }

    public static void main(String[] args) throws IOException {
        filters();
        measurements();
    }
}
