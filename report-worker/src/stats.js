// The public numbers for the project site (GitHub Pages). The cron rebuilds them every 3 hours and keeps them in
// KV. GET /public/stats only reads that copy: nobody can start a rebuild, and no request reads D1.
// The numbers hold no report text, no log and no install id: counts, versions, models and statuses only.

const KEY = "public:stats";
const EVERY_MS = 3 * 60 * 60 * 1000;
const LAST_REPORTS = 10;

/** Rebuilds the copy when it is 3 hours old or older. Called by every cron run (every 15 min). */
export async function refresh(env, now = Date.now()) {
  const old = await env.QUICKBUDS_KV.get(KEY, "json");
  if (old && now - Date.parse(old.at) < EVERY_MS) return false;
  await env.QUICKBUDS_KV.put(KEY, JSON.stringify(await build(env, now)));
  return true;
}

/** The numbers from D1. Few rows: the queries read the installs, the reports and 30 days of activity once. */
export async function build(env, now = Date.now()) {
  const q = async (sql) => (await env.DB.prepare(sql).all()).results;
  const [totals, act, active7, status, last, tested] = await Promise.all([
    q("SELECT COUNT(*) AS installs FROM installs"),
    q("SELECT COUNT(DISTINCT CASE WHEN day = date('now','-1 day') THEN id END) AS dau, " +
      "COUNT(DISTINCT CASE WHEN day >= date('now','-7 day') AND day < date('now') THEN id END) AS wau, " +
      "COUNT(DISTINCT id) AS mau FROM activity WHERE day >= date('now','-30 day') AND day < date('now')"),
    q("SELECT platform, version, COUNT(*) AS n FROM installs WHERE last_day >= date('now','-7 day') GROUP BY platform, version"),
    q("SELECT status, COUNT(*) AS n FROM reports GROUP BY status"),
    q(`SELECT at, app, model, categories, status FROM reports ORDER BY id DESC LIMIT ${LAST_REPORTS}`),
    q("SELECT DISTINCT model FROM reports WHERE categories = 'Test' AND status = 'done' ORDER BY model"),
  ]);
  return {
    at: new Date(now).toISOString(),
    installs: totals[0]?.installs ?? 0,
    dau: act[0]?.dau ?? 0,
    wau: act[0]?.wau ?? 0,
    mau: act[0]?.mau ?? 0,
    // Installs seen in the last 7 days, by platform and app version.
    active: active7.map((r) => ({ platform: r.platform, version: r.version, n: r.n })),
    reports: Object.fromEntries(status.map((r) => [r.status, r.n])),
    last: last.map((r) => ({
      at: r.at,
      app: r.app,
      model: r.model,
      test: String(r.categories || "").split(",").includes("Test"),
      status: r.status,
    })),
    tested: tested.map((r) => r.model),
  };
}

/** GET /public/stats: the stored copy, open to any site. 503 before the first build. */
export async function serve(env) {
  const body = await env.QUICKBUDS_KV.get(KEY);
  return new Response(body ?? JSON.stringify({ error: "not built yet" }), {
    status: body ? 200 : 503,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "access-control-allow-origin": "*",
      // Only a real copy may stay in a cache; the answer before the first build must not.
      "cache-control": body ? "public, max-age=900" : "no-store",
    },
  });
}
