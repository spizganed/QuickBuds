// Digest scheduling: seeding on an empty DB, batch queueing, and sanitizing public app strings.
import { test } from "node:test";
import assert from "node:assert/strict";
import { scheduled } from "../src/digest.js";

class KV {
  constructor() { this.m = new Map(); }
  async get(k) { return this.m.has(k) ? this.m.get(k) : null; }
  async put(k, v) { this.m.set(k, v); }
}

test("empty DB seeds 0 and does not drop the first reports on the next run", async () => {
  const kv = new KV();
  const batches = [];
  let rows = [];
  const env = {
    QUICKBUDS_KV: kv,
    DISCORD_WEBHOOK_PUBLIC: "https://discord.test/public",
    DIGEST: { sendBatch: async (msgs) => { batches.push(msgs); } },
    DB: {
      prepare(sql) {
        const st = {
          binds: [],
          bind(...b) { st.binds = b; return st; },
          first: async () => (rows.length ? Math.max(...rows.map((r) => r.id)) : null),
          all: async () => ({ results: rows.filter((r) => r.id > st.binds[0]) }),
        };
        return st;
      },
    },
  };

  await scheduled({}, env, {});
  assert.equal(await kv.get("digest:last_id"), "0");
  assert.equal(batches.length, 0);

  rows = [
    { id: 1, app: "QuickBuds 1.2.3 Linux", model: "OPPO Enco Free2", categories: "UI", description: "hi", status: "new" },
    { id: 2, app: "bad @everyone", model: "OPPO Enco Free2", categories: "Other", description: "x", status: "new" },
  ];
  await scheduled({}, env, {});
  assert.equal(await kv.get("digest:last_id"), "2");
  assert.equal(batches.length, 1);
  assert.equal(batches[0].length, 4);
  assert.equal(batches[0][1].body.to, "public");
  assert.match(batches[0][1].body.text, /^#1 · 1\.2\.3 Linux · /);
  assert.match(batches[0][3].body.text, /^#2 · - · /);
});
