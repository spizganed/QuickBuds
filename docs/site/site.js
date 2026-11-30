// The QuickBuds site. All data loads in the browser: the releases and the stars from the GitHub API, the model list
// from the repo (app/src/main/assets/models.json), and the public numbers from the report Worker (/public/stats),
// which its own cron rebuilds every 3 hours.
'use strict';
const REPO = 'spizganed/QuickBuds';
const MODELS_URL = `https://raw.githubusercontent.com/${REPO}/beta/app/src/main/assets/models.json`;
const STATS_URL = 'https://quickbuds-report.spizganed.workers.dev/public/stats';
const BRANDS = ['OnePlus', 'OPPO', 'realme', 'DIZO'];
const STATUS = { new: 'New', working: 'In progress', done: 'Done', needs_btsnoop: 'Needs a capture', no_log: 'No log', no_description: 'No description', unsupported: 'Not supported' };
const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
const $ = (s, r = document) => r.querySelector(s);
const esc = (t) => String(t ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const fmt = (n) => Number(n).toLocaleString('en');
const json = (url) => fetch(url).then((r) => (r.ok ? r.json() : Promise.reject(new Error(url + ': ' + r.status))));
const CHEVRON = '<svg class="ch" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6"/></svg>';

function ago(iso) {
  const s = (Date.now() - Date.parse(iso)) / 1000;
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  const d = Math.round(s / 86400);
  return d === 1 ? 'yesterday' : `${d} days ago`;
}

// ---- Motion: content rises in once; the glass follows the pointer; numbers count up ----
const seen = new IntersectionObserver((entries) => {
  for (const e of entries) {
    if (!e.isIntersecting) continue;
    const el = e.target;
    const sib = [...el.parentElement.children].filter((c) => c.classList.contains('reveal'));
    el.style.transitionDelay = reduced ? '0ms' : `${Math.min(sib.indexOf(el), 6) * 60}ms`;
    el.classList.add('in');
    el.dispatchEvent(new Event('shown'));
    seen.unobserve(el);
  }
}, { threshold: 0.12 });
const watch = (root = document) => root.querySelectorAll('.reveal:not(.in)').forEach((el) => seen.observe(el));

document.addEventListener('pointermove', (e) => {
  const el = e.target.closest?.('.glass');
  if (!el) return;
  const r = el.getBoundingClientRect();
  el.style.setProperty('--mx', `${e.clientX - r.left}px`);
  el.style.setProperty('--my', `${e.clientY - r.top}px`);
}, { passive: true });

function countUp(el, to) {
  if (reduced) { el.textContent = fmt(to); return; }
  const t0 = performance.now(), dur = 1100;
  const step = (t) => {
    const p = Math.min(1, (t - t0) / dur), k = 1 - Math.pow(1 - p, 3);
    el.textContent = fmt(Math.round(to * k));
    if (p < 1) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

/** Sets a tile's number; it counts up when the tile is on screen. */
function tile(key, value) {
  const b = $(`[data-k="${key}"]`);
  if (!b || value == null) return;
  const card = b.closest('.reveal');
  if (card.classList.contains('in')) countUp(b, value);
  else card.addEventListener('shown', () => countUp(b, value), { once: true });
}

// ---- Tooltip for the bars ----
const tip = $('#tip');
document.addEventListener('pointerover', (e) => {
  const t = e.target.closest?.('[data-tip]');
  if (!t) { tip.hidden = true; return; }
  tip.textContent = t.dataset.tip;
  tip.hidden = false;
});
document.addEventListener('pointermove', (e) => {
  if (tip.hidden) return;
  tip.style.left = `${Math.min(e.clientX + 14, innerWidth - tip.offsetWidth - 8)}px`;
  tip.style.top = `${e.clientY + 16}px`;
}, { passive: true });

/** A bar list: label, a bar that grows when shown, the value. One colour: one series. */
function bars(el, rows, total, unit = '%') {
  if (!rows.length) { el.innerHTML = '<p class="empty">No data yet.</p>'; return; }
  const max = Math.max(...rows.map((r) => r.n));
  el.innerHTML = rows.map((r) => {
    const share = total ? (r.n / total) * 100 : 0;
    const shown = unit === '%' ? `${share < 1 ? share.toFixed(1) : Math.round(share)}%` : fmt(r.n);
    return `<div class="bar" data-tip="${esc(r.label)}: ${fmt(r.n)}${total ? ` (${share.toFixed(1)}%)` : ''}"><span class="l">${esc(r.label)}</span>` +
      `<span class="track"><span class="fill" data-w="${(r.n / max) * 100}"></span></span><span class="v">${shown}</span></div>`;
  }).join('');
  const grow = () => el.querySelectorAll('.fill').forEach((f) => { f.style.width = `${f.dataset.w}%`; });
  const card = el.closest('.reveal');
  if (card.classList.contains('in')) requestAnimationFrame(grow);
  else card.addEventListener('shown', () => setTimeout(grow, 150), { once: true });
}

// ---- Releases ----
const FILES = [
  [/\.apk$/, 'Android', 'APK'],
  [/-windows-x64-setup\.exe$/, 'Windows', 'Installer'],
  [/-windows-x64\.zip$/, 'Windows', 'Portable zip'],
  [/\.AppImage$/, 'Linux', 'AppImage'],
  [/-macos\.dmg$/, 'macOS', 'DMG'],
];
const files = (rel) => (rel?.assets || []).map((a) => {
  const f = FILES.find(([re]) => re.test(a.name));
  return f && { os: f[1], kind: f[2], url: a.browser_download_url, size: a.size, order: FILES.indexOf(f) };
}).filter(Boolean).sort((x, y) => x.order - y.order);
const mb = (b) => `${(b / 1048576).toFixed(b > 10485760 ? 0 : 1)} MB`;

function releaseCard(rel, beta) {
  if (!rel) return '';
  const date = new Date(rel.published_at).toLocaleDateString('en', { day: 'numeric', month: 'short', year: 'numeric' });
  const dl = (rel.assets || []).reduce((s, a) => s + a.download_count, 0);
  return `<article class="card glass"><h3>${beta ? 'Beta' : 'Stable'}<span class="tag${beta ? ' beta' : ''}">${beta ? 'test versions' : 'recommended'}</span></h3>` +
    `<div class="ver">${esc(rel.tag_name.replace(/^v/, ''))}</div><div class="meta">${date} · ${fmt(dl)} downloads</div>` +
    `<div class="files">${files(rel).map((f) => `<a class="btn sm${beta ? '' : ' pri'}" href="${f.url}">${f.os} <small>${f.kind} · ${mb(f.size)}</small></a>`).join('')}</div>` +
    `<details><summary>What's new</summary><div class="notes">${esc(rel.body || '')}</div></details></article>`;
}

function platformCards(stable, beta) {
  const pick = (os) => files(stable).filter((f) => f.os === os);
  const pickBeta = (os) => files(beta).filter((f) => f.os === os);
  const card = (name, text, list, extra = '') =>
    `<article class="card glass reveal"><h3>${name}${extra}</h3><p>${text}</p>${list.length ? `<p style="margin-top:12px"><a class="btn sm" href="${list[0].url}">Download ${list[0].kind}</a></p>` : ''}</article>`;
  const mac = pick('macOS').length ? pick('macOS') : pickBeta('macOS');
  $('#platforms').innerHTML =
    card('Android', 'Android 8 or later. Home screen widgets, Quick Settings tiles and a status chip.', pick('Android')) +
    card('Windows', 'Windows 10 and 11. An installer for your user, or a portable zip. Tray icon.', pick('Windows')) +
    card('Linux', 'One AppImage. BlueZ for Bluetooth. Also an Arch package (<a href="https://github.com/spizganed/QuickBuds/blob/main/docs/INSTALL-LINUX.md">Linux install</a>).', pick('Linux')) +
    card('macOS', mac.length ? 'macOS 12 or later, Apple silicon and Intel. In beta: the first start needs right-click › Open.' : 'macOS 12 or later. It comes first in a beta.', mac, '<span class="chip" style="height:22px;font-size:11px">beta</span>');
  watch($('#platforms'));
}

async function loadReleases() {
  try {
    const [list, repo] = await Promise.all([json(`https://api.github.com/repos/${REPO}/releases?per_page=100`), json(`https://api.github.com/repos/${REPO}`)]);
    const pub = list.filter((r) => !r.draft && /^v\d/.test(r.tag_name));
    const stable = pub.find((r) => !r.prerelease);
    const beta = pub.find((r) => r.prerelease && (!stable || Date.parse(r.published_at) > Date.parse(stable.published_at)));
    $('#releases').innerHTML = releaseCard(stable, false) + releaseCard(beta, true);
    platformCards(stable, beta);
    tile('stars', repo.stargazers_count);
    tile('downloads', list.reduce((s, r) => s + r.assets.reduce((t, a) => t + a.download_count, 0), 0));
  } catch (e) {
    $('#releases').innerHTML = `<article class="card glass"><p>The releases did not load. <a href="https://github.com/${REPO}/releases">Open the releases on GitHub</a>.</p></article>`;
    platformCards(null, null);
  }
}

// ---- Supported earbuds: brands that open to their models ----
function brandList(groups, tested) {
  const el = $('#brands');
  el.innerHTML = groups.map((g, i) =>
    `<div><button class="brand-row glass" aria-expanded="false" aria-controls="m${i}"><b>${esc(g.brand)}</b><span class="n">${g.names.length} models${tested.size ? ` · ${g.names.filter((n) => tested.has(n.toLowerCase())).length} tested` : ''}</span>${CHEVRON}</button>` +
    `<div class="models" id="m${i}"><div><ul>${g.names.map((n) => `<li${tested.has(n.toLowerCase()) ? ' class="t"' : ''}>${esc(n)}</li>`).join('')}</ul></div></div></div>`).join('');
  el.addEventListener('click', (e) => {
    const b = e.target.closest('.brand-row');
    if (!b) return;
    const open = b.getAttribute('aria-expanded') !== 'true';
    b.setAttribute('aria-expanded', String(open));
    b.nextElementSibling.classList.toggle('open', open);
  });
}

async function loadModels(statsP) {
  try {
    const m = await json(MODELS_URL);
    const stats = await statsP.catch(() => null);
    const tested = new Set((stats?.tested || []).map((n) => n.toLowerCase()));
    const uniq = (a) => [...new Set(a)].sort((x, y) => x.localeCompare(y, 'en', { numeric: true }));
    const names = (m.whiteList || []).map((x) => x.name);
    const groups = BRANDS.map((b) => ({ brand: b, names: uniq(names.filter((n) => n.startsWith(b + ' '))) }));
    const rest = uniq(names.filter((n) => !BRANDS.some((b) => n.startsWith(b + ' '))));
    if (rest.length) groups.push({ brand: 'Other', names: rest });
    groups.push({ brand: 'Soundcore', names: uniq((m.soundcore || []).map((x) => x.name)) });
    brandList(groups.filter((g) => g.names.length), tested);
  } catch (e) {
    $('#brands').innerHTML = `<div class="card glass"><p>The model list did not load. <a href="https://github.com/${REPO}/blob/main/docs/MODELS.md">Open it on GitHub</a>.</p></div>`;
  }
}

// ---- Numbers from the report Worker ----
function showStats(s) {
  $('#statsAt').textContent = `Counts from the apps' daily ping and the problem reports, updated ${ago(s.at)}. No report text, no log and no install id are public.`;
  for (const k of ['installs', 'month', 'week', 'day']) tile(k, s[k]);
  const total = s.active.reduce((t, r) => t + r.n, 0);
  const byVer = new Map(), byOs = new Map();
  for (const r of s.active) {
    byVer.set(r.version, (byVer.get(r.version) || 0) + r.n);
    byOs.set(r.platform, (byOs.get(r.platform) || 0) + r.n);
  }
  const ver = [...byVer].map(([label, n]) => ({ label, n })).sort((a, b) => b.n - a.n);
  const top = ver.slice(0, 6);
  const other = ver.slice(6).reduce((t, r) => t + r.n, 0);
  if (other) top.push({ label: 'Other versions', n: other });
  bars($('#versions'), top, total);
  bars($('#platformsChart'), [...byOs].map(([label, n]) => ({ label, n })).sort((a, b) => b.n - a.n), total);
  const rep = Object.entries(s.reports).map(([k, n]) => ({ label: STATUS[k] || k, n })).sort((a, b) => b.n - a.n);
  bars($('#statuses'), rep, rep.reduce((t, r) => t + r.n, 0), 'n');
  $('#lastReports').innerHTML = s.last.map((r) =>
    `<li><span class="m">${esc(r.model)}</span><span class="a">${esc(String(r.app).replace(/^QuickBuds /, ''))} · ${r.test ? 'model test' : 'problem'} · ${ago(r.at)}</span><span class="st">${esc(STATUS[r.status] || r.status)}</span></li>`).join('') ||
    '<li class="empty">No reports yet.</li>';
}

// ---- Theme: system, dark or light; the choice stays in this browser ----
const THEMES = ['system', 'dark', 'light'];
const ICONS = {
  system: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><path d="M12 3v18" /><path d="M12 3a9 9 0 0 1 0 18z" fill="currentColor"/></svg>',
  dark: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/></svg>',
  light: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>',
};
function setTheme(t) {
  if (t === 'system') delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = t;
  const b = $('#theme');
  b.innerHTML = ICONS[t];
  b.setAttribute('aria-label', `Theme: ${t}`);
  b.dataset.t = t;
}
let saved = 'system';
try { saved = localStorage.getItem('theme') || 'system'; } catch (e) { /* no storage: the system choice */ }
setTheme(THEMES.includes(saved) ? saved : 'system');
$('#theme').addEventListener('click', () => {
  const t = THEMES[(THEMES.indexOf($('#theme').dataset.t) + 1) % THEMES.length];
  setTheme(t);
  try { localStorage.setItem('theme', t); } catch (e) { /* the choice lasts for this page only */ }
});

document.documentElement.classList.remove('no-js');
watch();
const statsP = json(STATS_URL);
statsP.then(showStats).catch(() => {
  $('#statsAt').textContent = 'The numbers did not load. They come back on the next visit.';
  for (const id of ['#versions', '#platformsChart', '#statuses']) $(id).innerHTML = '<p class="empty">No data.</p>';
});
loadReleases();
loadModels(statsP);
