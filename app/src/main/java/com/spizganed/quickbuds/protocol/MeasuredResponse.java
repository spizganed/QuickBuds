package com.spizganed.quickbuds.protocol;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.regex.Pattern;

/** One external trace. Only compare the same source, microphone, fit, volume and frequency grid. */
public final class MeasuredResponse {
    private static final Pattern SEPARATOR = Pattern.compile("(?:\\s*,\\s*|\\s+)");
    private static final int MAX_ROWS = 131072;
    private static final int MAX_CHARS = 8 * 1024 * 1024;

    public static final class Point {
        public final double hz, db;
        public final Double degrees;

        private Point(double hz, double db, Double degrees) {
            this.hz = hz;
            this.db = db;
            this.degrees = degrees;
        }
    }

    private final List<Point> points = new ArrayList<>();
    private boolean hasPhase;
    private MeasuredResponse() {}

    /** REW-style text. Dot decimals, Hz dB [degrees], lines starting with * or # are comments. */
    public static MeasuredResponse read(InputStream stream) throws IOException {
        MeasuredResponse result = new MeasuredResponse();
        // Bound allocation even for a document containing one huge line.
        try (BufferedReader in = new BufferedReader(new InputStreamReader(stream, StandardCharsets.UTF_8))) {
            int count = 0;
            StringBuilder line = new StringBuilder();
            int ch;
            do {
                ch = in.read();
                if ((ch != -1 && ++count > MAX_CHARS) || line.length() > 4096) throw new IOException();
                if (ch == '\n' || ch == -1) {
                    result.parse(line.toString().trim());
                    line.setLength(0);
                } else if (ch != 0xfeff) line.append((char) ch);
            } while (ch != -1);
        } catch (NumberFormatException ex) {
            throw new IOException(ex);
        }
        if (result.points.size() < 2) throw new IOException();
        return result;
    }

    private void parse(String line) throws IOException {
        if (line.isEmpty() || line.startsWith("*") || line.startsWith("#")) return;
        String[] f = SEPARATOR.split(line, -1);
        if (points.isEmpty() && f[0].equalsIgnoreCase("Hz") && (f.length == 2 || f.length == 3)
                && f[1].equalsIgnoreCase("dB") && (f.length == 2 || f[2].equalsIgnoreCase("deg"))) return;
        if (f.length != 2 && f.length != 3) throw new IOException();
        double hz = Double.parseDouble(f[0]), db = Double.parseDouble(f[1]);
        Double phase = f.length == 3 ? Double.valueOf(f[2]) : null;
        if (!Double.isFinite(hz) || hz < 0 || !(Math.abs(db) <= 500)
                || (phase != null && !(Math.abs(phase) <= 1e8))) throw new IOException();
        if (hz < 20 || hz > 20000) return;
        if (points.size() >= MAX_ROWS || (!points.isEmpty() && hz <= points.get(points.size()-1).hz))
            throw new IOException();
        points.add(new Point(hz, db, phase));
        // Some exports put zeros everywhere when phase is absent.
        if (phase != null && phase != 0) hasPhase = true;
    }

    public int size() { return points.size(); }
    public Point point(int index) { return points.get(index); }

    public boolean matches(MeasuredResponse other) {
        if (size() != other.size()) return false;
        for (int i = 0; i < size(); i++) if (point(i).hz != other.point(i).hz) return false;
        return true;
    }

    public int nearest(double hz) {
        int lo = 0, hi = size() - 1;
        while (lo < hi) {
            int mid = (lo + hi) >>> 1;
            if (point(mid).hz < hz) lo = mid + 1;
            else hi = mid;
        }
        return lo > 0 && hz - point(lo-1).hz < point(lo).hz - hz ? lo - 1 : lo;
    }

    public Point delta(MeasuredResponse b, int i) {
        Point aPoint = point(i), bPoint = b.point(i);
        if (aPoint.hz != bPoint.hz) throw new IllegalArgumentException();
        Double angle = hasPhase && b.hasPhase && aPoint.degrees != null && bPoint.degrees != null
                ? FilterResponse.wrap(bPoint.degrees - aPoint.degrees) : null;
        return new Point(aPoint.hz, bPoint.db - aPoint.db, angle);
    }

    public void writeCsv(Writer out, MeasuredResponse b) throws IOException {
        if (!matches(b)) throw new IOException();
        out.write("Hz,A_dB,B_dB,B_minus_A_dB,wrapped_delta_deg\n");
        for (int i = 0; i < size(); i++) {
            Point d = delta(b, i);
            out.write(d.hz + "," + point(i).db + "," + b.point(i).db + "," + d.db + ","
                    + (d.degrees == null ? "" : d.degrees) + "\n");
        }
    }
}
