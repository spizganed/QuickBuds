package com.spizganed.quickbuds.protocol;

import java.io.IOException;
import java.io.Writer;

/** One point of the digital transfer function. Delay is local group delay, not link latency. */
public final class FilterResponse {
    public final double db, degrees, ms;

    private FilterResponse(double db, double degrees, double ms) {
        this.db = db;
        this.degrees = wrap(degrees);
        this.ms = ms;
    }

    public static double wrap(double degrees) {
        return degrees - 360 * Math.floor((degrees + 180) / 360);
    }

    /** OPPO-PROTOCOL §20. Sections arrive denominator first, then numerator. */
    public static FilterResponse at(float[] c, int fs, int hz) {
        if (c == null || c.length == 0 || c.length % 6 != 0 || hz <= 0 || hz >= fs / 2.0) return null;
        double w = 2 * Math.PI * hz / fs;
        double c1 = Math.cos(w), s1 = Math.sin(w), c2 = Math.cos(2*w), s2 = Math.sin(2*w);
        double db = 0, phase = 0, delay = 0;
        for (int i = 0; i < c.length; i += 3) {
            int sign = i % 6 == 0 ? -1 : 1;
            double x = c[i+1], y = c[i+2];
            double re = c[i] + x*c1 + y*c2;
            double im = -x*s1 - y*s2;
            double power = re*re + im*im;
            if (!(power > 0) || !Double.isFinite(power)) return null;
            db += sign * 10 * Math.log10(power);
            phase += sign * Math.atan2(im, re);
            // -d arg(H)/dw = (Im H * Re H' - Re H * Im H') / |H|^2 in samples.
            double dr = -x*s1 - 2*y*s2;
            double di = -x*c1 - 2*y*c2;
            delay += sign * (im*dr - re*di) / power;
        }
        return new FilterResponse(db, Math.toDegrees(phase), delay * 1000 / fs);
    }

    /** A snapshot for one ear. A missing expected scan cannot be treated as a zero-dB filter. */
    public static final class Ear {
        private final float[] hearing, scan;
        private final int scanRate;
        private final boolean needsScan;

        public Ear(float[] hearing, float[] scan, int scanRate, boolean needsScan) {
            this.hearing = hearing.clone();
            this.scan = scan == null ? null : scan.clone();
            this.scanRate = scanRate;
            this.needsScan = needsScan || scan != null;
        }

        public FilterResponse hearing(int hz) { return at(hearing, 44100, hz); }
        public FilterResponse scan(int hz) { return at(scan, scanRate, hz); }

        public FilterResponse total(int hz) {
            FilterResponse h = hearing(hz);
            if (h == null || !needsScan) return h;
            FilterResponse s = scan(hz);
            if (s == null) return null;
            return new FilterResponse(h.db + s.db, h.degrees + s.degrees, h.ms + s.ms);
        }
    }

    /** One-Hz sampling of the calculated profile, never of the combined acoustic output. */
    public static void writeCsv(Writer out, Ear left, Ear right) throws IOException {
        out.write("Hz,L_test_dB,L_scan_dB,L_total_dB,L_deg,L_group_ms,R_test_dB,R_scan_dB,R_total_dB,R_deg,R_group_ms,R_minus_L_dB\n");
        for (int hz = 20; hz <= 20000; hz++) {
            FilterResponse l = left.total(hz), r = right.total(hz);
            out.write(Integer.toString(hz));
            writeEar(out, left, hz, l);
            writeEar(out, right, hz, r);
            out.write(",");
            if (l != null && r != null) out.write(Double.toString(r.db - l.db));
            out.write("\n");
        }
    }

    private static void writeEar(Writer out, Ear ear, int hz, FilterResponse total) throws IOException {
        FilterResponse h = ear.hearing(hz), s = ear.scan(hz);
        out.write("," + (h == null ? "" : h.db) + "," + (s == null ? "" : s.db));
        out.write(total == null ? ",,," : "," + total.db + "," + total.degrees + "," + total.ms);
    }
}
