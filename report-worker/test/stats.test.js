// The public numbers: rebuilt only after 3 hours, served only from KV, with no report text.
import { test } from "node:test";
import assert from "node:assert/strict";
import { build, refresh, serve } from "../src/stats.js";

class KV {
  constructor() { this.m = new Map(); }
  async get(k, type) { const v = this.m.get(k); return v == null ? null : type === "json" ? JSON.parse(v) : v; }
  async put(k, v) { this.m.set(k, v); }
}

/** A D1 stand-in that answers each query by a word in it, and counts the queries. */
function db() {
  const d = { calls: 0 };
  d.prepare = (sql) => ({
    all: async () => {
      d.calls++;
      if (sql.includes("COUNT(*) AS installs")) return { results: [{ installs: 4871, day: 297, week: 1141, month: 3779 }] };
      if (sql.includes("GROUP BY platform, version")) return { results: [{ platform: "Android", version: "6.4.2", n: 400 }] };
      if (sql.includes("GROUP BY status")) return { results: [{ status: "done", n: 221 }, { status: "new", n: 3 }] };
      if (sql.includes("ORDER BY id DESC")) return { results: [{ at: "2026-11-29T21:49:44Z", app: "QuickBuds 6.4.0 Android", model: "OPPO Enco Free2", categories: "Test", status: "done", description: "secret", log: "secret" }] };
      if (sql.includes("DISTINCT model")) return { results: [{ model: "OnePlus Buds 4" }] };
      return { results: [] };
    },
  });
  return d;
}

test("the numbers carry no report text", async () => {
  const s = await build({ DB: db() }, Date.parse("2026-11-30T20:00:00Z"));
  assert.equal(s.installs, 4871);
  assert.equal(s.week, 1141);
  assert.equal(s.day, 297);
  assert.deepEqual(s.reports, { done: 221, new: 3 });
  assert.deepEqual(s.active, [{ platform: "Android", version: "6.4.2", n: 400 }]);
  assert.deepEqual(s.last[0], { at: "2026-11-29T21:49:44Z", app: "QuickBuds 6.4.0 Android", model: "OPPO Enco Free2", test: true, status: "done" });
  assert.ok(!JSON.stringify(s).includes("secret"));
});

test("a rebuild comes only after 3 hours", async () => {
  const env = { DB: db(), QUICKBUDS_KV: new KV() };
  const t0 = Date.parse("2026-11-30T12:00:00Z");
  assert.equal(await refresh(env, t0), true);
  const calls = env.DB.calls;
  assert.equal(await refresh(env, t0 + 2 * 3600_000), false);
  assert.equal(env.DB.calls, calls);
  assert.equal(await refresh(env, t0 + 3 * 3600_000), true);
});

test("the endpoint reads only the stored copy", async () => {
  const env = { DB: db(), QUICKBUDS_KV: new KV() };
  const before = await serve(env);
  assert.equal(before.status, 503);
  assert.equal(before.headers.get("cache-control"), "no-store");
  assert.equal(env.DB.calls, 0);
  await refresh(env, Date.now());
  const r = await serve(env);
  assert.equal(r.status, 200);
  assert.equal(r.headers.get("access-control-allow-origin"), "*");
});

test("multi-category Test and invalid app strings are handled safely", async () => {
  const DB = {
    prepare: (sql) => ({
      all: async () => {
        if (sql.includes("ORDER BY id DESC")) {
          return {
            results: [
              { at: "2026-12-15T10:00:00Z", app: "QuickBuds 6.6.3-beta.1 Android", model: "OPPO Enco Free2", categories: "UI, Test", status: "new" },
              { at: "2026-12-15T09:00:00Z", app: "spam https://evil.test", model: "OPPO Enco Free2", categories: "Other", status: "new" },
            ],
          };
        }
        return { results: [] };
      },
    }),
  };
  const s = await build({ DB }, Date.parse("2026-12-15T12:00:00Z"));
  assert.equal(s.last[0].app, "QuickBuds 6.6.3-beta.1 Android");
  assert.equal(s.last[0].test, true);
  assert.equal(s.last[1].app, "");
  assert.equal(s.last[1].test, false);
});
