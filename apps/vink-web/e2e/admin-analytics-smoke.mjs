// Real-stack Chromium verification for Issue #1030 (Vink Admin: Hệ thống → Thống kê) against
// live `vink-app`, `vink-identity`, `vink-worker`, the loopback `admin-host` and a dedicated
// scratch PostgreSQL. Phase `admin-analytics` seeds a small public corpus with per-day views,
// lets the real worker roll it up (after one pass it made fail on a held lock) and reads the
// page; phase `admin-analytics-off` runs an App with `VINK_STAFF_ANALYTICS=disabled` and a
// traffic dashboard link. Numbers on the page are compared with the App's answer and with SQL
// over the owner's `work_view_days`, metadata snapshots and first publications (#1031: group
// tables and the content block); states the App reports are compared word for word.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { closeSync, openSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { Wire, call, enterAdmin } from './publication-author-smoke.mjs';
import { staffSignInFull } from './admin-moderation-smoke.mjs';

const OVERVIEW = '/api/v1/staff/analytics/overview';
const PROTOBUF = 'application/protobuf';
const REASON = 'verify web #1030';
const TRAFFIC = 'https://traffic.example.invalid/vink';
const SCRATCHES = ['vink_admin_analytics_scratch_web', 'vink_admin_analytics_off_scratch_web'];
const LOCK_APP = 'vink-1030-lock-' + process.pid;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const frame = (page) => page.eval('new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))');

// ---- scratch PostgreSQL ------------------------------------------------------------------------

// The owner-role URL of this phase's scratch; kept out of every child (the worker, Chrome).
const SCRATCH = process.env.VINK_ANALYTICS_SCRATCH;
delete process.env.VINK_ANALYTICS_SCRATCH;

function scratch() {
  const url = SCRATCH && new URL(SCRATCH);
  if (!url || !SCRATCHES.includes(url.pathname.slice(1)) ||
      !['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname))
    throw new Error('phase admin-analytics needs its loopback scratch database');
  return {
    PATH: process.env.PATH,
    PGHOST: url.hostname.replace(/^\[(.*)\]$/, '$1'),
    PGPORT: url.port,
    // Loopback scratch only. Avoid a Kerberos negotiation on every short-lived
    // psql connection that would include unrelated background work in the SQL ledger.
    PGGSSENCMODE: 'disable',
    PGDATABASE: url.pathname.slice(1),
    PGUSER: decodeURIComponent(url.username),
    PGPASSWORD: decodeURIComponent(url.password),
  };
}

function sql(query) {
  return execFileSync('psql', ['-XAtq', '-v', 'ON_ERROR_STOP=1'], { env: scratch(), input: query, encoding: 'utf8' }).trim();
}

async function until(read, what, timeout = 45000) {
  const deadline = Date.now() + timeout;
  for (;;) {
    const value = read();
    if (value) return value;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`);
    await sleep(250);
  }
}

/** Sixteen public works by three authors, each read every day from the counting start (15:17 on
 * the Vietnam day ten days ago) to today. Every day then has 16 works and 3 authors: enough for
 * ANL-03, so the series is shown. The first day and the days before it make 30 days partial.
 *
 * #1031: works 1–5 are “Thơ 1031”, 6–10 “Tản văn 1031”, 11–15 have no form (“Chưa phân loại”)
 * and 16 alone is “Truyện ngắn 1031”, too small to show; roots “Gia đình 1031” on 1–10 and 16,
 * “Ký ức 1031” on 6–15. Works 1–6 were first published 200 days ago (older works), 7–8 have a
 * legacy time two days ago (left out of new works), 9–16 were first published three days ago. */
const TAGS = [
  ['form-tho', 'form', 'Thơ 1031', 'thơ-1031'],
  ['form-tan-van', 'form', 'Tản văn 1031', 'tản-văn-1031'],
  ['form-truyen', 'form', 'Truyện ngắn 1031', 'truyện-ngắn-1031'],
  ['theme-gia-dinh', 'theme', 'Gia đình 1031', 'gia-đình-1031'],
  ['theme-ky-uc', 'theme', 'Ký ức 1031', 'ký-ức-1031'],
];
// The serving fixture adds one readable bot work with views. Keep the #1036
// load benchmark unchanged. The oracle excludes the known fixture by ID.
const botWork = "md5('vink-1030:work17')::uuid";
const seed = (works = 17, lookback = 10) => `
BEGIN;
CREATE FUNCTION pg_temp.id(k text) RETURNS uuid LANGUAGE sql IMMUTABLE AS
  $$ SELECT md5('vink-1030:' || k)::uuid $$;
${TAGS.map(([key, facet, label, slug]) => `
INSERT INTO tags (id, facet, label, slug, status) VALUES (pg_temp.id('${key}'), '${facet}', '${label}', '${slug}', 'active');
INSERT INTO tag_names (slug, tag_id, kind) VALUES ('${slug}', pg_temp.id('${key}'), 'canonical');
UPDATE tag_catalog SET version = version + 1;
INSERT INTO tag_catalog_changes (catalog_version, operation, tag_id, slug, changed, authority)
  SELECT version, 'create', pg_temp.id('${key}'), '${slug}', true, 'operator' FROM tag_catalog;`).join('')}
CREATE TEMP TABLE fx ON COMMIT DROP AS
  SELECT n, pg_temp.id('work' || n) AS work_id, pg_temp.id('author' || (1 + (n - 1) % 3)) AS owner_id,
         pg_temp.id('rev' || n) AS revision_id, pg_temp.id('snap' || n) AS snapshot_id,
         now() - CASE WHEN n <= 6 THEN interval '200 days' WHEN n <= 8 THEN interval '2 days'
                      ELSE interval '3 days' END AS pub_at,
         CASE WHEN n <= 5 THEN pg_temp.id('form-tho') WHEN n <= 10 THEN pg_temp.id('form-tan-van')
              WHEN n = 16 THEN pg_temp.id('form-truyen') END AS form,
         CASE WHEN n <= 5 OR n = 16 THEN ARRAY[pg_temp.id('theme-gia-dinh')]
              WHEN n <= 10 THEN ARRAY[pg_temp.id('theme-gia-dinh'), pg_temp.id('theme-ky-uc')]
              ELSE ARRAY[pg_temp.id('theme-ky-uc')] END AS themes
    FROM generate_series(1, ${works}) AS n;
INSERT INTO principals (id, display_name, created_at)
  SELECT pg_temp.id('author' || a), 'Tác giả 1030 ' || a, now() - interval '90 days'
    FROM generate_series(1, 3) AS a;
${works === 17 ? `
INSERT INTO principals (id, display_name, kind) VALUES (pg_temp.id('bot'), 'Bot 1294', 'bot');
INSERT INTO principal_bindings (authority, subject_id, principal_id)
  VALUES ('vink-automation', pg_temp.id('subject')::text, pg_temp.id('bot'));
UPDATE fx SET owner_id = pg_temp.id('bot') WHERE n = 17;` : ''}
ALTER TABLE works DISABLE TRIGGER initialize_first_publication;
ALTER TABLE publications DISABLE TRIGGER record_first_publication;
INSERT INTO works (id, owner_id, created_at) SELECT work_id, owner_id, pub_at - interval '1 day' FROM fx;
INSERT INTO revisions (id, work_id, title, document, content_hash, created_by, created_at)
  SELECT revision_id, work_id, 'Tác phẩm 1030 số ' || n, '{"format":"default","source":"Một dòng."}'::jsonb,
         encode(sha256(convert_to('vink-document-content', 'UTF8') ||
           int8send(octet_length('default')::bigint) || convert_to('default', 'UTF8') ||
           int8send(octet_length('Tác phẩm 1030 số ' || n)::bigint) || convert_to('Tác phẩm 1030 số ' || n, 'UTF8') ||
           int8send(octet_length('Một dòng.')::bigint) || convert_to('Một dòng.', 'UTF8')), 'hex'),
         owner_id, pub_at - interval '1 hour' FROM fx;
INSERT INTO work_metadata_snapshots (id, work_id, metadata_version, digest)
  SELECT snapshot_id, work_id, 1, work_metadata_digest(form, themes) FROM fx;
INSERT INTO work_metadata_snapshot_tags (snapshot_id, slot, tag_id, facet)
  SELECT snapshot_id, 0, form, 'form' FROM fx WHERE form IS NOT NULL
  UNION ALL
  SELECT snapshot_id, t.slot::smallint, t.id, 'theme' FROM fx, unnest(themes) WITH ORDINALITY AS t (id, slot);
INSERT INTO work_revision_moderation (work_id, revision_id, decision_version, moderation,
    provenance_kind, admin_actor, admin_verdict, admin_reason, review_level)
  SELECT work_id, revision_id, 2, 'approved', 'admin', pg_temp.id('author1'), 'approve', 'Duyệt mẫu', 'moderator'
    FROM fx WHERE owner_id = pg_temp.id('bot');
INSERT INTO publications (work_id, revision_id, generation, published_at, metadata_snapshot_id)
  SELECT work_id, revision_id, 1, pub_at, snapshot_id FROM fx;
INSERT INTO work_publications (work_id, audience, lifecycle, generation, intent_revision_id,
                               intent_generation, pointer_revision_id, pointer_intent_generation,
                               review_withdrawn_revision_id, review_withdrawn_intent_generation,
                               ever_public, public_epoch, updated_at)
  SELECT work_id, 'public', 'active', 2, revision_id, 2, revision_id, 2, NULL, NULL,
         ARRAY[revision_id], 1, pub_at FROM fx;
INSERT INTO work_first_publications (work_id, provenance, source, first_published_at, legacy_published_at)
  SELECT work_id, CASE WHEN n IN (7, 8) THEN 'legacy' ELSE 'exact' END,
         CASE WHEN n IN (7, 8) THEN 'existing_pointer' ELSE 'pointer_insert' END,
         CASE WHEN n IN (7, 8) THEN NULL ELSE pub_at END, CASE WHEN n IN (7, 8) THEN pub_at END
    FROM fx;
ALTER TABLE works ENABLE TRIGGER initialize_first_publication;
ALTER TABLE publications ENABLE TRIGGER record_first_publication;
DELETE FROM work_view_counting;
INSERT INTO work_view_counting (singleton, started_at)
  VALUES (true, ((now() AT TIME ZONE 'Asia/Ho_Chi_Minh')::date - ${lookback} + time '15:17') AT TIME ZONE 'Asia/Ho_Chi_Minh');
INSERT INTO work_view_days (work_id, day, views)
  SELECT work_id, d::date, 1 + (n * 7 + extract(day FROM d)::int * 3) % 11
    FROM fx, generate_series((now() AT TIME ZONE 'Asia/Ho_Chi_Minh')::date - ${lookback},
                             (now() AT TIME ZONE 'Asia/Ho_Chi_Minh')::date, interval '1 day') AS d;
COMMIT;`;

/** What the owner's source says for the days of a period, as the rollup must reproduce it. */
function sourceDays(first, last) {
  // Days come from the App's answer: only a Vietnam date ever reaches the SQL text.
  for (const day of [first, last]) assert.match(String(day), /^\d{4}-\d{2}-\d{2}$/, `day ${day}`);
  const rows = sql(`SELECT d.day, sum(d.views) FROM work_view_days d
                      JOIN readable_work_publications p USING (work_id)
                     WHERE d.work_id <> ${botWork} AND d.day BETWEEN '${first}' AND '${last}' GROUP BY d.day ORDER BY d.day;`);
  return new Map(rows.split('\n').filter(Boolean).map((line) => {
    const [day, views] = line.split('|');
    return [day, Number(views)];
  }));
}

/** #1031: the owner's views of a period by main group and by root theme, from the bound metadata
 * snapshots (every seeded tag is active and unmerged, so no chain to follow). */
function sourceGroups(first, last) {
  for (const day of [first, last]) assert.match(String(day), /^\d{4}-\d{2}-\d{2}$/, `day ${day}`);
  const parse = (rows) => new Map(rows.split('\n').filter(Boolean).map((line) => {
    const [key, views] = line.split('|');
    return [key, Number(views)];
  }));
  const views = `SELECT d.work_id, sum(d.views) AS views FROM work_view_days d
                   JOIN readable_work_publications p USING (work_id)
                  WHERE d.work_id <> ${botWork} AND d.day BETWEEN '${first}' AND '${last}' GROUP BY d.work_id`;
  const forms = parse(sql(`SELECT coalesce(t.tag_id::text, 'unclassified'), sum(v.views) FROM (${views}) v
      JOIN publications p USING (work_id)
      LEFT JOIN work_metadata_snapshot_tags t ON t.snapshot_id = p.metadata_snapshot_id AND t.slot = 0
     GROUP BY 1;`));
  const themes = parse(sql(`SELECT t.tag_id, sum(v.views) FROM (${views}) v
      JOIN publications p USING (work_id)
      JOIN work_metadata_snapshot_tags t ON t.snapshot_id = p.metadata_snapshot_id AND t.slot > 0
     GROUP BY 1;`));
  return { forms, themes };
}

/** #1031: new works, their authors and the works left out, as the owner's first publications say. */
function sourceContent(first, last) {
  for (const day of [first, last]) assert.match(String(day), /^\d{4}-\d{2}-\d{2}$/, `day ${day}`);
  const start = `('${first}'::date)::timestamp AT TIME ZONE 'Asia/Ho_Chi_Minh'`;
  const end = `('${last}'::date + 1)::timestamp AT TIME ZONE 'Asia/Ho_Chi_Minh'`;
  const [works, authors, excluded, old] = sql(`SELECT
      count(*) FILTER (WHERE f.provenance = 'exact' AND f.first_published_at >= ${start} AND f.first_published_at < ${end}),
      count(DISTINCT w.owner_id) FILTER (WHERE f.provenance = 'exact' AND f.first_published_at >= ${start} AND f.first_published_at < ${end}),
      count(*) FILTER (WHERE f.provenance = 'unknown' OR (f.provenance = 'legacy' AND f.legacy_published_at >= ${start})),
      count(*) FILTER (WHERE coalesce(f.first_published_at, f.legacy_published_at) <= ${start} - interval '90 days'
                         AND EXISTS (SELECT 1 FROM work_view_days d WHERE d.work_id = p.work_id
                                       AND d.day BETWEEN '${first}' AND '${last}'))
    FROM readable_work_publications p JOIN works w ON w.id = p.work_id
    LEFT JOIN work_first_publications f ON f.work_id = p.work_id WHERE p.work_id <> ${botWork};`).split('|').map(Number);
  return { works, authors, excluded, old };
}

const sourceState = () => {
  const [failure, watermark, disabled, responses, contributors, accounts] = sql(
    `SELECT coalesce(failure, ''), coalesce(watermark::text, ''), disabled_at IS NOT NULL,
            (SELECT coalesce(watermark::text, '') FROM analytics_source_state WHERE source = 'responses'),
            (SELECT coalesce(watermark::text, '') FROM analytics_source_state WHERE source = 'contributors'),
            (SELECT coalesce(watermark::text, '') FROM analytics_source_state WHERE source = 'identity_accounts')
       FROM analytics_source_state WHERE source = 'views';`,
  ).split('|');
  // #1032/#1033: the watermarks of the job's other sources, which run after the views.
  return { failure, watermark, disabled: disabled === 't', responses, contributors, accounts };
};

// ---- the real worker ---------------------------------------------------------------------------

function startWorker(logDir, settings) {
  const fd = openSync(join(logDir, 'worker-1030.log'), 'a', 0o600);
  try {
    return spawn(process.env.VINK_E2E_WORKER_BIN, [], {
      // The lock test also enables the reputation consumer to prove independent progress.
      env: {
        ...process.env, VINK_LOG_FORMAT: 'text', VINK_WORKER_REPUTATION: 'disabled',
        VINK_WORKER_EVALUATION: 'disabled', VINK_WORKER_OUTBOX: 'disabled', ...settings,
      },
      stdio: ['ignore', fd, fd],
    });
  } finally { closeSync(fd); }
}

async function stop(child) {
  if (!child || child.exitCode !== null || child.signalCode !== null) return;
  const end = once(child, 'exit');
  child.kill('SIGTERM');
  const timer = setTimeout(() => child.kill('SIGKILL'), 8000);
  try { await end; } finally { clearTimeout(timer); }
}

/** One worker run until `done()` holds on the source state; the worker is stopped after it. */
async function workerUntil(logDir, settings, done, what) {
  const worker = startWorker(logDir, settings);
  try {
    return await until(() => {
      if (worker.exitCode !== null) throw new Error(`vink-worker exited (${worker.exitCode}) before ${what}`);
      const state = sourceState();
      return done(state) && state;
    }, what);
  } finally { await stop(worker); }
}

/** A pass made to fail on a real lock: another session holds `analytics_view_days` exclusively,
 * so the worker's recompute waits past its `lock_timeout` and records `lock`. */
async function failedPass(logDir, drain = false) {
  const holder = spawn('psql', ['-XAtq', '-c',
    'BEGIN; LOCK TABLE analytics_view_days IN EXCLUSIVE MODE; SELECT pg_sleep(60); COMMIT;'],
  { env: { ...scratch(), PGAPPNAME: LOCK_APP }, stdio: 'ignore' });
  try {
    await until(() => sql(`SELECT count(*) FROM pg_locks l JOIN pg_stat_activity a USING (pid)
                            WHERE a.application_name = '${LOCK_APP}' AND l.granted
                              AND l.relation = 'analytics_view_days'::regclass;`) === '1', 'lock holder');
    // A nonempty watermark may belong to an earlier pass. Require independent progress.
    const prior = sourceState();
    return await workerUntil(logDir, { VINK_WORKER_ANALYTICS: 'enabled', VINK_WORKER_REPUTATION: drain ? 'enabled' : 'disabled' },
      (s) => s.failure === 'lock' && ['responses', 'contributors', 'accounts'].every(
        (source) => s[source] && s[source] !== prior[source]) &&
        (!drain || sql('SELECT count(*) FROM reputation_events') === '0'), 'a pass failed on the lock');
  } finally {
    sql(`SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = current_database() AND application_name = '${LOCK_APP}';`);
    await stop(holder);
  }
}

// ---- reading the page --------------------------------------------------------------------------

/** `page.waitFor` that, on timeout, says what the Thống kê page showed instead. */
async function waitOn(page, expression, what, timeout) {
  try {
    await page.waitFor(expression, what, timeout);
  } catch (error) {
    const seen = await page.eval(`JSON.stringify({
      path: location.pathname,
      facts: { ...(document.getElementById('analytics-period-facts')?.dataset ?? {}) },
      blocks: document.getElementById('analytics-blocks')?.dataset.period ?? null,
      problem: document.getElementById('analytics-problem')?.textContent.trim().slice(0, 240) ?? null,
      main: document.querySelector('main')?.innerText.trim().slice(0, 240) ?? document.body.innerText.trim().slice(0, 240),
    })`).catch((e) => `unreadable (${e.message})`);
    throw new Error(`${error.message}; the page showed ${seen}`);
  }
}

const SETTLED = "document.getElementById('analytics-period-facts')?.dataset.reading === 'false'";
const shown = (period) => `${SETTLED} && document.getElementById('analytics-blocks')?.dataset.period === '${period}'`;

/** The page shows one tab of blocks at a time. */
const TAB_BLOCKS = {
  works: ['analytics-views', 'analytics-content'], community: ['analytics-responses', 'analytics-members'], search: ['analytics-search'],
};
const TABS = Object.keys(TAB_BLOCKS);
async function openTab(page, tab) {
  await page.click(`#analytics-tab-${tab}`);
  await waitOn(page, `document.getElementById('analytics-tab-${tab}')?.getAttribute('aria-selected') === 'true' &&
    document.getElementById('analytics-panel')?.getAttribute('aria-labelledby') === 'analytics-tab-${tab}'`, `tab ${tab}`);
}
/** `read` on each tab in turn, leaving the first open; once when one notice replaces the tabs. */
async function everyTab(page, read) {
  if (!(await page.eval("Boolean(document.getElementById('analytics-tabs'))"))) return [await read()];
  const seen = [];
  for (const tab of TABS) {
    await openTab(page, tab);
    seen.push(await read(tab));
  }
  await openTab(page, TABS[0]);
  return seen;
}

// #1032: a Top table with rows is a <table>, without rows a tile; both carry the state and the
// number of rows drawn. `said` is what the number's block says for all its numbers, then its own
// notes. `off` names each block whose numbers are replaced by one reason, its own or its tab's.
const tiles = async (page) => {
  const seen = await everyTab(page, async (tab) => ({ tab, ...await page.eval(`({
    notice: document.getElementById('analytics-off')?.dataset.reason ?? null,
    off: Object.fromEntries([...document.querySelectorAll('#analytics-blocks [data-off]')].map((block) => [block.id, block.dataset.off])),
    tiles: Object.fromEntries([...document.querySelectorAll('#analytics-blocks .vk-admin-metric, table#analytics-responses-top-endorsed, table#analytics-responses-top-commented')].map((tile) => {
      const text = (nodes) => [...nodes].map((n) => n.textContent.trim());
      const notes = text(tile.tagName === 'TABLE' ? tile.parentElement.querySelectorAll(':scope > p') : tile.querySelectorAll('.vk-admin-metric__note'));
      return [tile.id, {
        state: tile.dataset.state ?? null, value: tile.dataset.value ?? null,
        rows: tile.dataset.rows === undefined ? null : Number(tile.dataset.rows),
        numerator: tile.dataset.numerator ?? null, denominator: tile.dataset.denominator ?? null,
        value_text: tile.querySelector('.vk-admin-metric__value')?.textContent.trim() ?? '',
        kind: tile.querySelector('.vk-admin-metric__value')?.dataset.kind ?? null,
        change: tile.querySelector('.vk-admin-metric__change')?.textContent.trim() ?? null,
        notes, said: [...text(tile.closest('section').querySelectorAll('.vk-admin-analytics__fresh > p')), ...notes],
      }];
    })),
  })`) }));
  for (const one of seen) {
    if (one.notice) for (const block of one.tab ? TAB_BLOCKS[one.tab] : Object.values(TAB_BLOCKS).flat()) one.off[block] = one.notice;
  }
  return { ...Object.assign({}, ...seen.map((one) => one.tiles)), off: Object.assign({}, ...seen.map((one) => one.off)) };
};
const dayRows = (page) => page.eval(`[...document.querySelectorAll('#analytics-views-days tbody tr')].map((row) => ({
  day: row.dataset.day, state: row.dataset.state, value: row.dataset.value ?? null,
  label: row.querySelector('th')?.textContent.trim(), cell: row.querySelector('td')?.textContent.trim(),
}))`);
const facts = (page) => page.eval(`['analytics-period-days', 'analytics-period-compared']
  .map((id) => document.getElementById(id)?.textContent.trim() ?? '').join(' | ')`);
/** #1031: a group table as the page draws it: its state, and its rows when it has some. */
const groupTables = (page) => page.eval(`Object.fromEntries(['analytics-views-form', 'analytics-views-theme'].map((id) => {
  const el = document.getElementById(id);
  return [id, el && { state: el.dataset.state, rows: [...el.querySelectorAll('tbody tr')].map((row) => ({
    kind: row.dataset.kind, state: row.dataset.state, value: row.dataset.value ?? null,
    label: row.querySelector('th')?.textContent.trim(),
    number: [...row.querySelector('td').childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.data).join('').trim(),
  })) }];
}))`);
/** What stands on the page when every number is switched off for one reason. */
const offNotice = (page) => page.eval(`({
  text: document.getElementById('analytics-off')?.textContent.trim() ?? '',
  tiles: document.querySelectorAll('#analytics-blocks :is(.vk-admin-metric, table)').length,
  tabs: Boolean(document.getElementById('analytics-tabs')),
  reading: document.getElementById('analytics-blocks')?.dataset.period ?? null,
})`);
const coverageNote = (page) => page.eval("document.querySelector('#analytics-content-new-works [data-note=coverage]')?.textContent.trim() ?? null");

/** Đọc lại, then wait for that read to settle (the facts region flips `data-reading`). */
async function readAgain(page, period) {
  await page.eval(`(() => {
    const facts = document.getElementById('analytics-period-facts');
    window.__analyticsReads = 0;
    new MutationObserver(() => { if (facts.dataset.reading === 'true') window.__analyticsReads += 1; })
      .observe(facts, { attributes: true, attributeFilter: ['data-reading'] });
  })()`);
  await page.click('#analytics-read');
  await waitOn(page, `window.__analyticsReads > 0 && ${shown(period)}`, `${period} read again`);
}

async function choose(page, period) {
  await page.click(`label:has(#analytics-period-${period})`);
  await waitOn(page, shown(period), `${period} shown`);
}

const vnDay = (day) => day.split('-').reverse().join('/');
const nextDay = (day) => new Date(Date.parse(`${day}T00:00:00Z`) + 86400e3).toISOString().slice(0, 10);
const pad = (n) => String(n).padStart(2, '0');
/** RFC 3339 instant → "HH:MM, DD/MM/YYYY" in Vietnam time (UTC+7, no daylight saving). */
const vnTime = (instant) => {
  const t = new Date(Date.parse(instant) + 7 * 3600e3);
  return `${pad(t.getUTCHours())}:${pad(t.getUTCMinutes())}, ${pad(t.getUTCDate())}/${pad(t.getUTCMonth() + 1)}/${t.getUTCFullYear()}`;
};
const viCount = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, '.');
const VALUE_STATES = ['observed', 'partial', 'stale'];
const ACCOUNTS = 'analytics-members-new-accounts';
// #1035: the serving App samples its own searches; the search block has its own source.
const SEARCH_TILES = ['analytics-search-empty', 'analytics-search-dropped'];
const searchGroupRows = async (page) => {
  await openTab(page, 'search');
  const rows = await page.eval("document.getElementById('analytics-search-groups')?.dataset.rows ?? null");
  await openTab(page, TABS[0]);
  return rows;
};
/** The Thấm of a work's row in Top Thấm, or null without one; the block itself must be there. */
const endorsedRow = async (page, work) => {
  await openTab(page, 'community');
  const value = await page.eval(`document.getElementById('analytics-responses-top-endorsed').querySelector('tr[data-work="${work}"]')?.dataset.value ?? null`);
  await openTab(page, TABS[0]);
  return value;
};
const CONTRIBUTOR_COUNTS = ['analytics-members-dau', 'analytics-members-wau', 'analytics-members-mau'];
const CONTRIBUTOR_RATES = ['analytics-members-return-1', 'analytics-members-return-7', 'analytics-members-return-30'];

/** #1033 (ANL-M-11): distinct contributors over Vietnam days first..last, from the owner rows. */
const sourceContributors = (first, last) => Number(sql(
  `SELECT count(DISTINCT s.p) FROM (
      SELECT w.owner_id AS p, f.first_published_at AS at FROM work_first_publications f
        JOIN readable_work_publications r ON r.work_id = f.work_id JOIN works w ON w.id = f.work_id
       WHERE f.provenance = 'exact' AND f.work_id <> ${botWork}
      UNION ALL
      SELECT c.author_id, c.created_at FROM comments c JOIN discussion_threads t ON t.id = c.thread_id
        JOIN readable_work_publications r ON r.work_id = t.work_id
       WHERE c.review = 'approved' AND c.removal IS NULL) s
    WHERE (s.at AT TIME ZONE 'Asia/Ho_Chi_Minh')::date BETWEEN '${first}' AND '${last}'
      AND NOT EXISTS (SELECT 1 FROM account_deletions a WHERE a.principal_id = s.p)
      AND NOT EXISTS (SELECT 1 FROM social_retirements x WHERE x.principal_id = s.p);`,
));
const LABELS = {
  not_collected: 'Chưa có dữ liệu', suppressed: 'Ẩn vì mẫu nhỏ', unavailable: 'Không đọc được nguồn',
  disabled: 'Đang tắt', not_implemented: 'Chưa có nguồn',
};
const BLOCK_TILES = {
  content: ['analytics-content-new-works', 'analytics-content-new-authors', 'analytics-content-old-works', 'analytics-content-old-views'],
  responses: ['analytics-responses-top-endorsed', 'analytics-responses-top-commented', 'analytics-responses-roots', 'analytics-responses-replies'],
  members: ['analytics-members-new-accounts', 'analytics-members-dau', 'analytics-members-wau', 'analytics-members-mau',
    'analytics-members-return-1', 'analytics-members-return-7', 'analytics-members-return-30'],
  search: ['analytics-search-empty', 'analytics-search-dropped'],
};
const API_TILES = {
  'analytics-content-new-works': (o) => o.content.new_works, 'analytics-content-new-authors': (o) => o.content.new_authors,
  'analytics-content-old-works': (o) => o.content.old_works_viewed, 'analytics-content-old-views': (o) => o.content.old_works_views,
  'analytics-responses-top-endorsed': (o) => o.responses.top_endorsed, 'analytics-responses-top-commented': (o) => o.responses.top_commented,
  'analytics-responses-roots': (o) => o.responses.root_comments, 'analytics-responses-replies': (o) => o.responses.replies,
  'analytics-members-new-accounts': (o) => o.members.new_accounts, 'analytics-members-dau': (o) => o.members.contributors_day,
  'analytics-members-wau': (o) => o.members.contributors_week, 'analytics-members-mau': (o) => o.members.contributors_month,
  'analytics-members-return-1': (o) => o.members.return_day_1, 'analytics-members-return-7': (o) => o.members.return_day_7,
  'analytics-members-return-30': (o) => o.members.return_day_30,
  'analytics-search-empty': (o) => o.search.empty_results, 'analytics-search-dropped': (o) => o.search.dropped_samples,
};

/** Every tile against the App's answer: same state, digits only beside a value state, and the
 * dictionary's words otherwise (ANL-INV-02 on the page). */
function sameTiles(ui, api, label, check) {
  const wrong = [];
  // One reason may stand for a block only when every number there is switched off for it.
  const replaced = (id) => ui.off[id.split('-').slice(0, 2).join('-')];
  const offFor = (status, reason) => status.state === 'disabled' && (status.reason ?? reason) === reason;
  const asOf = (status) => (status.as_of ? `ập nhật lúc ${vnTime(status.as_of)}` : null);
  for (const [id, of] of Object.entries(API_TILES)) {
    const cell = of(api);
    const tile = ui[id];
    const state = cell.status.state;
    if (replaced(id)) {
      if (tile || !offFor(cell.status, replaced(id))) wrong.push(`${id}: replaced by ${replaced(id)} while ${state}`);
      continue;
    }
    // Shared once per block or said by the number itself, the last word on freshness is its own.
    if (tile && asOf(cell.status) && !tile.said.filter((line) => /ập nhật lúc/.test(line)).at(-1)?.endsWith(asOf(cell.status)))
      wrong.push(`${id}: ${JSON.stringify(tile.said)} does not say ${asOf(cell.status)}`);
    if (!tile || tile.state !== state) { wrong.push(`${id}: ${tile?.state} ≠ ${state}`); continue; }
    // #1032: a Top table draws exactly the rows the App sent while its state shows values.
    if (cell.top !== undefined && VALUE_STATES.includes(state) && tile.rows !== cell.top.length)
      wrong.push(`${id}: ${tile.rows} rows ≠ ${cell.top.length}`);
    if (!VALUE_STATES.includes(state)) {
      if (tile.value !== null || tile.numerator !== null || /\d/.test(tile.value_text) || tile.value_text !== LABELS[state])
        wrong.push(`${id}: ${JSON.stringify(tile)}`);
    }
  }
  const site = ui['analytics-views-site'];
  const s = api.views.site;
  if (replaced('analytics-views-site')) {
    if (site || ![s, api.views.by_form, api.views.by_theme, ...api.views.days.map((d) => d.views)]
      .every((cell) => offFor(cell.status, replaced('analytics-views-site')))) wrong.push('site: replaced while not switched off');
  } else if (site?.state !== s.status.state) wrong.push(`site: ${site?.state} ≠ ${s.status.state}`);
  else if (VALUE_STATES.includes(s.status.state)) {
    if (site.value !== String(s.value) || site.value_text !== `${viCount(s.value)} lượt`) wrong.push(`site ${JSON.stringify(site)} ≠ ${s.value}`);
  } else if (site.value !== null || /\d/.test(site.value_text) || site.value_text !== LABELS[s.status.state]) wrong.push(`site ${JSON.stringify(site)}`);
  check(wrong.length === 0, `#1030 ${label}: every tile shows the App's state; digits only for observed/partial/stale (${wrong.join('; ') || 'ok'})`);
}

/** #1031: each group table as the App answered it: same state, the same rows in order with
 * digits only beside a value state, and no row while the state shows no number. */
function sameGroups(tables, api, label, check) {
  const wrong = [];
  for (const [id, table] of [['analytics-views-form', api.views.by_form], ['analytics-views-theme', api.views.by_theme]]) {
    const ui = tables[id];
    const rows = table.groups ?? [];
    if (!ui && table.status.state === 'disabled' && rows.length === 0) continue; // sameTiles checks what replaces it
    if (!ui || ui.state !== table.status.state) { wrong.push(`${id}: ${ui?.state} ≠ ${table.status.state}`); continue; }
    if (ui.rows.length !== rows.length) { wrong.push(`${id}: ${ui.rows.length} rows ≠ ${rows.length}`); continue; }
    rows.forEach((row, i) => {
      const drawn = ui.rows[i];
      const value = VALUE_STATES.includes(row.views.status.state) ? String(row.views.value) : null;
      const name = row.kind === 'tag' ? row.label : row.kind === 'unclassified' ? 'Chưa phân loại' : 'Các thể loại ẩn vì mẫu nhỏ';
      if (drawn.kind !== row.kind || drawn.value !== value || drawn.label !== name ||
          drawn.number !== (value === null ? LABELS[row.views.status.state] : viCount(Number(value))))
        wrong.push(`${id}[${i}]: ${JSON.stringify(drawn)}`);
    });
    if (!VALUE_STATES.includes(table.status.state) && rows.length) wrong.push(`${id}: rows beside ${table.status.state}`);
  }
  check(wrong.length === 0, `#1031 ${label}: both group tables show the App's state and rows (${wrong.join('; ') || 'ok'})`);
}

/** #1031: the rows of a period against the owner's source: each named or unclassified main group
 * and each theme equals its SQL sum, the main groups and the hidden rest add up to the site total,
 * and the theme table has no hidden row. */
function groupsMatchSource(api, label, check) {
  const { forms, themes } = sourceGroups(api.first_day, api.last_day);
  const key = (row) => (row.kind === 'unclassified' ? 'unclassified' : row.tag_id);
  const formRows = api.views.by_form.groups;
  const visible = formRows.filter((row) => row.kind !== 'hidden');
  const hidden = formRows.filter((row) => row.kind === 'hidden');
  const site = api.views.site.value;
  const sum = formRows.reduce((total, row) => total + row.views.value, 0);
  const bad = [
    ...visible.filter((row) => row.views.value !== forms.get(key(row))).map((row) => `${row.label ?? row.kind}: ${row.views.value} ≠ ${forms.get(key(row))}`),
    ...api.views.by_theme.groups.filter((row) => row.kind !== 'tag' || row.views.value !== themes.get(row.tag_id))
      .map((row) => `${row.label}: ${row.views.value} ≠ ${themes.get(row.tag_id)}`),
  ];
  const truyen = formRows.some((row) => row.label === 'Truyện ngắn 1031');
  const restUncompared = hidden.length === 1 && (hidden[0].views.change ?? null) === null;
  check(formRows.length > 0 && bad.length === 0 && sum === site && restUncompared && !truyen,
  `#1031 AC-01/AC-02 ${label}: main groups equal SQL, add up to ${site} with one hidden row; the single “Truyện ngắn” work has no row (${bad.join('; ') || 'ok'})`);
}

/** The innermost elements that reach past the viewport's right edge, to name the culprit. */
const overflowing = (page) => page.eval(`(() => {
  const past = (e) => e.getBoundingClientRect().right > innerWidth + 0.5;
  const name = (e) => e.id ? '#' + e.id
    : e.tagName.toLowerCase() + (typeof e.className === 'string' && e.className.trim() ? '.' + e.className.trim().split(/\\s+/)[0] : '');
  return [...document.body.querySelectorAll('*')]
    .filter((e) => past(e) && ![...e.children].some(past))
    .slice(0, 4)
    .map((e) => name(e) + '@' + Math.round(e.getBoundingClientRect().right));
})()`);

async function noOverflow(page, label, check) {
  const [width0, height0] = await page.eval('[innerWidth, innerHeight]');
  const failures = [];
  try {
    for (const text of ['', '200%']) {
      await page.eval(`document.documentElement.style.fontSize = ${JSON.stringify(text)}`);
      await everyTab(page, async (tab = 'notice') => {
        await page.eval("document.querySelectorAll('#analytics-blocks details').forEach((fold) => { fold.open = true; })");
        for (const width of [320, 390, 834, 1440]) {
          await page.viewport(width, 844);
          await frame(page);
          const fits = await page.eval(`innerWidth === ${width} && document.documentElement.scrollWidth <= innerWidth`);
          if (!fits) failures.push(`${tab} ${width}px${text ? ' ' + text : ''} [${(await overflowing(page)).join(' ')}]`);
        }
      });
    }
  } finally {
    await page.eval("document.documentElement.style.fontSize = ''");
    await page.viewport(width0, height0);
    await frame(page);
  }
  check(failures.length === 0, `#1030 AC-02 ${label}: no tab scrolls sideways at 320/390/834/1440 px with 100% and 200% text, every disclosure open (${failures.join(', ') || 'ok'})`);
}

async function storageIsEmpty(page) {
  return page.eval(`(async () => localStorage.length === 0 && sessionStorage.length === 0 &&
    (typeof indexedDB.databases !== 'function' || (await indexedDB.databases()).length === 0))()`);
}

async function capture(page, scene, check) {
  try {
    for (const width of [390, 1440]) {
      await page.viewport(width, 900);
      await page.eval('window.scrollTo(0, 0)');
      for (const theme of ['light', 'dark']) {
        await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: theme }] });
        await frame(page);
        const context = await page.capture(`admin-1030-${scene}-${width}x900-${theme}`, {
          scenario: '#1030-admin-analytics', state: scene,
          requestedScene: { width, height: 900, scale: 100, theme: 'system' },
          emulatedColorScheme: theme, target: '#analytics-page',
          boundary: 'Admin CSR · App + Identity + worker + PostgreSQL scratch',
        });
        check(context.effectiveTheme === theme, `#1030 ${scene} renders ${theme} at ${width}px`);
      }
      await page.eval("document.documentElement.style.fontSize = '200%'");
      await frame(page);
      await page.capture(`admin-1030-${scene}-${width}x900-text200-dark`, {
        scenario: '#1030-admin-analytics', state: scene,
        requestedScene: { width, height: 900, scale: 200, theme: 'system' },
        emulatedColorScheme: 'dark', target: '#analytics-page',
        boundary: 'Admin CSR · App + Identity + worker + PostgreSQL scratch',
      });
      await page.eval("document.documentElement.style.fontSize = ''");
    }
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
    await page.viewport(1440, 900);
    await frame(page);
  }
}

async function signedInStaff(page, openPage, ctx, label) {
  const cli = (...argv) => execFileSync(process.env.VINK_E2E_APP_BIN, argv, { env: process.env, stdio: 'pipe' });
  const browserContextId = (await page.cdp.send('Target.createBrowserContext', { disposeOnDetach: false })).browserContextId;
  const product = await openPage(browserContextId);
  const staff = await openPage(browserContextId);
  const stamp = Date.now().toString(36);
  const { principal, staff: account } = await enterAdmin(product, ctx, `thong-ke-${label}-1030-${stamp}@vi-du.vn`, `Thống kê ${label} 1030 [Mẫu]`);
  cli('admin', 'add', principal, `${REASON} ${label}`);
  await staff.viewport(1440, 900);
  await staff.goto(process.env.VINK_STAFF_ORIGIN + '/system');
  await staffSignInFull(staff, account, ctx, `staff ${label}`);
  return { product, staff, account, principal, browserContextId, cli };
}

async function openFromSystem(staff) {
  // The shell remounts while the session settles; click only once it is active on Hệ thống.
  await waitOn(staff, "location.pathname === '/system' && document.getElementById('admin-session')?.dataset.state === 'active' && Boolean(document.getElementById('system-analytics-link'))", 'Thống kê entry on Hệ thống');
  await frame(staff);
  await staff.click('#system-analytics-link');
  await waitOn(staff, `location.pathname === '/system/analytics' && ${shown('7d')}`, 'Thống kê opens on 7 days');
}

// ---- phases ------------------------------------------------------------------------------------

export async function adminAnalyticsPhase(page, { args, check, openPage, serving }) {
  if (!args.outbox) throw new Error('phase admin-analytics needs --outbox');
  if (!process.env.VINK_E2E_APP_BIN) throw new Error('phase admin-analytics needs VINK_E2E_APP_BIN');
  if (serving && !process.env.VINK_E2E_WORKER_BIN) throw new Error('phase admin-analytics needs VINK_E2E_WORKER_BIN');
  const ctx = { args, base: args.base, seen: new Set() };
  if (serving && process.env.ANALYTICS_BENCH === '1') return measureProduct({ page, args, openPage, ctx, check });
  if (serving) await servingPhase({ page, args, check, openPage, ctx });
  else await offPhase({ page, check, openPage, ctx });
}

// Use the same Reader, first-page search and CAS draft writes for load and fault tests.
async function productOperations(product, work) {
  const draft = await call(product, '/api/v1/drafts', { method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({work_id: crypto.randomUUID(), document: {format: 'markdown', source: 'Mưa'}}) });
  assert.equal(draft.status, 201);
  let version = draft.body.version;
  const operations = {
    reader: () => call(product, `/api/v1/works/${work}/reader`),
    search: () => call(product, '/api/v1/works?q=1030'),
    save: async () => {
      const result = await call(product, '/api/v1/drafts/' + draft.body.work_id, {
        method: 'PUT', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ expected_version: version, document: { format: 'markdown', source: '# Đo tải ' + version + '\n\nMột dòng.' } }),
      });
      if (result.status === 200) version = result.body.version;
      return result;
    },
  };
  return { operations, initialVersion: draft.body.version, draftPath: '/api/v1/drafts/' + draft.body.work_id };
}

async function checkProduct(product, work, check, label) {
  const { operations, initialVersion, draftPath } = await productOperations(product, work);
  const reader = await operations.reader();
  const search = await operations.search();
  const saved = await operations.save();
  const stored = await call(product, draftPath);
  check(reader.status === 200 && reader.body.status === 'published' && reader.body.work_id === work &&
    search.status === 200 && search.body.works.some((item) => item.work_id === work) &&
    saved.status === 200 && stored.status === 200 && stored.body.version === saved.body.version &&
    stored.body.document.format === 'markdown' &&
    stored.body.document.source === `# Đo tải ${initialVersion}\n\nMột dòng.`,
  `#1036 ${label}: Product reads and finds a public work and persists the draft`);
}

// Opt-in on the same throwaway cluster, with pg_stat_statements in template1.
// Only aggregate counts and elapsed times leave the probe. No SQL text or request bodies.
async function measureProduct({ page, args, openPage, ctx, check }, baseline = false) {
  const logDir = dirname(args.state);
  sql(seed(1000, 89));
  execFileSync(process.env.VINK_E2E_APP_BIN, ['principal', 'backfill-handles'], { stdio: 'pipe' });
  // The bulk seed can race autoanalyze. With statistics only on large tables,
  // PostgreSQL can rescan the tag lookup for every pair of works. Start both
  // sides of the benchmark with the entire scratch corpus analyzed.
  sql('ANALYZE');
  const { product, staff } = await signedInStaff(page, openPage, ctx, 'tai');
  const work = sql("SELECT md5('vink-1030:work16')::uuid");
  const { operations } = await productOperations(product, work);
  // Isolate App calls before the mixed workload starts. Identity has its own database.
  const count = () => Number(sql(`SELECT coalesce(sum(calls),0) FROM pg_stat_statements
    WHERE dbid=(SELECT oid FROM pg_database WHERE datname=current_database())
      AND userid='vink_verify_web_runtime'::regrole AND toplevel`));
  for (const [name, run] of Object.entries(operations)) {
    const counts = [];
    for (let i = 0; i < 6; i++) {
      const before = count();
      assert.equal((await run()).status, 200, name);
      counts.push(count() - before);
    }
    assert.ok(counts.every(n => n > 0));
    console.log('SQL1036', name, counts.join(','));
  }
  // A predates Analytics. Compare the same system endpoint there and on B with the job
  // disabled or running (control). Then add actual overview reads under normal and catch-up load.
  const status = () => call(staff, '/api/v1/staff/system/status');
  const overview = () => call(staff, OVERVIEW + '?period=7d');
  for (const mode of ['disabled', 'backlog', 'normal', 'control']) {
    for (let round = 1; round <= 3; round++) {
      if (!baseline && mode === 'backlog') {
        sql('TRUNCATE analytics_view_days, analytics_view_group_days, analytics_view_atom_days, analytics_content_windows');
      }
      const prior = baseline ? null : sourceState();
      const worker = baseline ? null : startWorker(logDir, { VINK_WORKER_ANALYTICS: mode === 'disabled' ? 'disabled' : 'enabled' });
      try {
        const start = performance.now();
        const admin = baseline || mode === 'disabled' || mode === 'control' ? status : overview;
        const rows = await Promise.all(Object.entries({ ...operations, admin })
          .map(async ([name, run]) => {
            const samples = [];
            let errors = 0;
            for (let i = 0; i < 100; i++) {
              const t = performance.now();
              const result = await run();
              if (result.status !== 200) errors++;
              samples.push(performance.now() - t);
            }
            samples.sort((a, b) => a - b);
            return [name, ...[49, 94, 98].map(i => +samples[i].toFixed(2)), errors];
          }));
        const rate = rows.length * 100 * 1000 / (performance.now() - start);
        console.log('LOAD1036', mode, round, rate.toFixed(1), JSON.stringify(rows));
        check(rows.every(row => !row[4]), `#1036 ${mode} ${round}: all four callers successful`);
        if (worker) {
          await until(() => {
            const state = sourceState();
            return mode === 'disabled' ? state.disabled : state.watermark && state.watermark !== prior.watermark &&
              state.contributors !== prior.contributors && !state.failure;
          }, mode);
          const metrics = sql(`SELECT round(extract(epoch FROM now()-watermark)::numeric,3),
            (SELECT sum(pg_total_relation_size(oid)) FROM pg_class WHERE relkind='r' AND relname LIKE 'analytics_%'),
            (SELECT count(*) FROM analytics_view_days), (SELECT sum(views) FROM analytics_view_days),
            (SELECT sum(views) FROM work_view_days) FROM analytics_source_state WHERE source='views'`).split('|');
          console.log('PG1036', mode, metrics.join('|'));
          if (mode !== 'disabled') {
            assert.equal(metrics[2], '90', 'retained days');
            assert.equal(metrics[3], metrics[4], 'rollup matches the public corpus');
          }
        }
      } finally { await stop(worker); }
    }
  }
}

async function endorse(product, path, revision) {
  const write = await call(product, path + '/endorsement/me', {
    method: 'PUT', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ revision_id: revision, command_key: crypto.randomUUID(), expected_order: 1, endorsed: true }),
  });
  assert.equal(write.status, 200);
}

// #1036: the seed supplies a readable work, never the endorsement or its rollup.
async function productToStaff(product, staff, logDir, cli, check) {
  const work = sql("SELECT md5('vink-1030:work16')::uuid");
  const revision = sql("SELECT md5('vink-1030:rev16')::uuid");
  const path = `/api/v1/works/${work}`;
  cli('reputation', 'activate', 'verify web #1036');
  cli('reputation', 'backfill', 'apply');
  const before = sourceState().responses;
  await endorse(product, path, revision);
  const candidate = () => sql(`SELECT value FROM analytics_top_works WHERE board='endorsed' AND work_id='${work}'`);
  check(sql(`SELECT count(*) FROM work_endorsements WHERE work_id='${work}' AND revision_id='${revision}' AND selected`) === '1'
    && !candidate(), '#1036: Product committed one Thấm before any candidate existed');
  assert.ok(Number(sql('SELECT count(*) FROM reputation_events')) > 0, 'pending reputation event');

  await workerUntil(logDir, { VINK_WORKER_ANALYTICS: 'enabled' },
    (s) => s.responses && s.responses !== before && candidate() === '1', 'the new endorsement rollup');
  const row = () => endorsedRow(staff, work);
  await readAgain(staff, '30d');
  check(await row() === '1', '#1036: Admin renders the Product endorsement after the worker pass');

  // Hide the revision while the worker is stopped. The public pointer goes away,
  // but the candidate remains and Reader must return only the hidden notice.
  sql(`BEGIN;
       DELETE FROM publications WHERE work_id='${work}';
       UPDATE work_publications SET audience='private', generation=generation+1,
         hidden_revision_id=pointer_revision_id, hidden_intent_generation=pointer_intent_generation,
         intent_revision_id=NULL, intent_generation=NULL, pointer_revision_id=NULL,
         pointer_intent_generation=NULL WHERE work_id='${work}';
       COMMIT;`);
  await readAgain(staff, '30d');
  const overview = async () => (await call(staff, OVERVIEW + '?period=30d')).body;
  const hidden = (await overview()).responses.top_endorsed;
  const reader = await call(product, path + '/reader');
  assert.equal(reader.status, 200);
  assert.equal(reader.cache, 'no-store');
  assert.deepEqual(reader.body, { status: 'hidden', work_id: work }, 'hidden Reader returns no publication data');
  check(candidate() === '1' && hidden.status.state === 'observed' && !hidden.top.some((r) => r.work_id === work)
    && await row() === null && (await call(product, path + '/publication')).status === 404,
  '#1036: Reader and Staff exclude the hidden work even with its old candidate still stored');

  const holder = spawn('psql', ['-XAtq', '-c',
    'BEGIN; LOCK TABLE analytics_top_works IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(60);'],
  { env: { ...scratch(), PGAPPNAME: LOCK_APP }, stdio: 'ignore' });
  try {
    await until(() => sql(`SELECT count(*) FROM pg_locks JOIN pg_stat_activity USING (pid)
      WHERE application_name='${LOCK_APP}' AND granted AND relation='analytics_top_works'::regclass`) === '1', 'Staff lock');
    await checkProduct(product, sql("SELECT md5('vink-1030:work15')::uuid"), check, 'Top locked');
    const start = performance.now();
    const result = await overview();
    check(result.responses.top_endorsed.status.reason === 'read_timeout' &&
      result.responses.top_endorsed.status.state === 'unavailable' && !result.responses.top_endorsed.top.length &&
      result.views.site.value != null && result.members.new_accounts.value != null,
    `#1036: only the locked block times out (${Math.round(performance.now() - start)} ms)`);
  } finally {
    sql(`SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = current_database() AND application_name = '${LOCK_APP}';`);
    await stop(holder);
  }
  const restored = (await overview()).responses.top_endorsed;
  check(restored.status.state === 'observed' && !restored.top.length && candidate() === '1',
    '#1036: after unlocking, Staff recovers without showing the hidden work or restarting the worker');
}

async function servingPhase({ page, args, check, openPage, ctx }) {
  console.log('Vink Admin Thống kê (#1030, real API + worker + PostgreSQL):');
  const logDir = dirname(args.state);
  sql(seed());
  execFileSync(process.env.VINK_E2E_APP_BIN, ['principal', 'backfill-handles'], { stdio: 'pipe' });

  // A first pass that fails on a held lock: no complete pass yet, so the source is unavailable.
  const failed = await failedPass(logDir);
  check(failed.failure === 'lock' && failed.watermark === '', '#1030 setup: the first worker pass failed on a real lock, before any watermark');

  const { product, staff, account, principal, cli, browserContextId } = await signedInStaff(page, openPage, ctx, 'mot');
  const wire = new Wire(staff);
  try {
    await wire.enable(['*' + OVERVIEW + '*']);
    await openFromSystem(staff);
    let api = (await call(staff, `${OVERVIEW}?period=7d`)).body;
    let ui = await tiles(staff);
    check(api.views.site.status.state === 'unavailable' && api.views.site.status.reason === 'source_lock' &&
      ui['analytics-views-site'].value_text === 'Không đọc được nguồn' &&
      ui['analytics-views-site'].said.includes('Lượt tổng hợp gần nhất không lấy được khóa kịp.'),
    '#1030 AC-03: a source that failed before any pass reads “Không đọc được nguồn” with its reason');
    check(ui[ACCOUNTS]?.state === 'observed' && ui[ACCOUNTS].value === String(api.members.new_accounts.value) &&
      BLOCK_TILES.content.every((id) => ui[id]?.state === 'unavailable' && ui[id].value_text === 'Không đọc được nguồn') &&
      BLOCK_TILES.responses.every((id) => ui[id]?.state === 'observed') &&
      CONTRIBUTOR_COUNTS.every((id) => ui[id]?.state === 'observed') &&
      CONTRIBUTOR_RATES.every((id) => !['not_implemented', 'unavailable', 'disabled'].includes(ui[id]?.state)) &&
      SEARCH_TILES.every((id) => !['not_implemented', 'unavailable', 'disabled'].includes(ui[id]?.state)),
      '#1030–#1035 AC-03: the content block shares the failed source; responses, contributors and search have their own sources, which passed; Identity registrations are independent');
    {
      const shown = VALUE_STATES.includes(api.search.empty_results.status.state);
      const rows = await searchGroupRows(staff);
      check(shown ? rows === String(api.search.groups.length) : rows === null,
        `#1035: the search groups region draws the App's ${api.search.groups.length} group rows only beside a rate (${rows})`);
    }
    sameTiles(ui, api, '7 days, source unavailable', check);
    sameGroups(await groupTables(staff), api, '7 days, source unavailable', check);
    check(!(await staff.eval("Boolean(document.getElementById('analytics-traffic'))")) && !api.traffic?.dashboard_url,
      '#1030 AC-03: without VINK_STAFF_ANALYTICS_TRAFFIC_URL the page has no traffic region and still works');
    check(wire.responses.some((r) => r.path === OVERVIEW && r.status === 200 && r.contentType === PROTOBUF && r.cache === 'no-store'),
      '#1030: the page reads the overview over Protobuf with Cache-Control: no-store');

    // ---- real numbers after a complete pass ----------------------------------------------------
    const passed = await workerUntil(logDir, { VINK_WORKER_ANALYTICS: 'enabled' }, (s) => s.watermark && !s.failure, 'a complete pass');
    check(Boolean(passed.watermark), '#1030 setup: the worker rolled the corpus up');
    await readAgain(staff, '7d');
    api = (await call(staff, `${OVERVIEW}?period=7d`)).body;
    ui = await tiles(staff);
    const botId = sql(`SELECT ${botWork}`);
    const reader = await call(product, `/api/v1/works/${botId}/reader`);
    check(reader.status === 200 && reader.body.status === 'published' && reader.body.work_id === botId &&
      Number(sql(`SELECT sum(views) FROM work_view_days WHERE work_id = ${botWork}`)) > 0,
    '#1294: Reader still serves the bot work and its views remain in Product');
    const week = sourceDays(api.first_day, api.last_day);
    const weekTotal = [...week.values()].reduce((a, b) => a + b, 0);
    check(['observed', 'stale'].includes(api.views.site.status.state) && api.views.site.value === weekTotal &&
      ui['analytics-views-site'].value === String(weekTotal) && ui['analytics-views-site'].value_text === `${viCount(weekTotal)} lượt`,
    `#1030 AC-02: 7 days shows ${weekTotal} views, the sum of the owner’s per-day views (SQL)`);
    sameTiles(ui, api, '7 days', check);
    sameGroups(await groupTables(staff), api, '7 days', check);
    groupsMatchSource(api, '7 days', check);
    const content7 = sourceContent(api.first_day, api.last_day);
    const coverage = await coverageNote(staff);
    check(api.content.new_works.value === content7.works && api.content.new_authors.value === content7.authors &&
      api.content.excluded_works.value === content7.excluded && content7.works === 8 && content7.excluded === 2 &&
      ui['analytics-content-new-works'].value === String(content7.works) &&
      coverage === `Không tính ${content7.excluded} tác phẩm chưa rõ ngày công khai đầu`,
    `#1031 AC-03: 7 days counts ${content7.works} new works by ${content7.authors} authors (SQL); the ${content7.excluded} legacy works are left out and said so`);
    check(['observed', 'stale'].includes(api.content.old_works_viewed.status.state) && api.content.old_works_viewed.value === content7.old && content7.old === 6 &&
      ui['analytics-content-old-works'].value === String(content7.old),
    `#1031: older works still read equal SQL (${content7.old})`);
    const rows7 = await dayRows(staff);
    check(rows7.length === 7 && rows7.every((row) => week.has(row.day) && row.value === String(week.get(row.day)) &&
      row.cell === viCount(week.get(row.day)) && row.label === vnDay(row.day)),
    '#1030 AC-02: the 7 days are a table, each day equal to SQL, dated DD/MM/YYYY');
    check(api.views.site.change?.comparison === 'previous_incomplete' &&
      ui['analytics-views-site'].change === 'Không so sánh: kỳ trước chưa trọn hoặc chưa thu',
    '#1030: a previous period that is not whole is not compared, and the page says why');
    const asOf = api.views.site.status.as_of;
    check(Boolean(asOf) && ui['analytics-views-site'].said.some((n) => n.endsWith(`ập nhật lúc ${vnTime(asOf)}`)),
      `#1030 AC-02: the update time is the source watermark in Vietnam time (${vnTime(asOf)})`);
    const period7 = await facts(staff);
    check(period7 === `7 ngày: ${vnDay(api.first_day)} – ${vnDay(api.last_day)} | So với ${vnDay(api.previous_first_day)} – ${vnDay(api.previous_last_day)}`,
      `#1030 AC-02: the period line names its days and the period compared (${period7})`);

    // ---- AC-04: an old period's late answer is dropped ------------------------------------------
    wire.holdResponse = { method: 'GET', suffix: OVERVIEW };
    await staff.click('#analytics-read');
    await wire.heldAnswer();
    await staff.click('label:has(#analytics-period-30d)');
    await waitOn(staff, shown('30d'), '30 days shown while the 7-day answer is held');
    await wire.releaseAnswer();
    await frame(staff);
    await sleep(300);
    check(await staff.eval(shown('30d')) && (await staff.eval("document.querySelectorAll('#analytics-views-days tbody tr').length")) === 30,
      '#1030 AC-04: the 7-day answer that arrives after choosing 30 days is dropped');

    api = (await call(staff, `${OVERVIEW}?period=30d`)).body;
    ui = await tiles(staff);
    sameTiles(ui, api, '30 days', check);
    sameGroups(await groupTables(staff), api, '30 days', check);
    groupsMatchSource(api, '30 days', check);
    const month = sourceDays(api.first_day, api.last_day);
    const monthTotal = [...month.values()].reduce((a, b) => a + b, 0);
    const status = api.views.site.status;
    check(status.state === 'partial' && api.views.site.value === monthTotal && ui['analytics-views-site'].value === String(monthTotal) &&
      vnTime(status.covered_until) === `00:00, ${vnDay(nextDay(api.last_day))}` &&
      ui['analytics-views-site'].notes[0] === `Thiếu một phần: chỉ có số từ ${vnTime(status.covered_from).replace(/^00:00, /, '')}`,
    `#1030 AC-02: 30 days is partial to the end of the period, says where its numbers start and equals SQL (${monthTotal})`);
    // #1033: DAU/WAU/MAU of the windows ending on the period's last day equal SQL.
    const back = (days) => new Date(Date.parse(`${api.last_day}T00:00:00Z`) - days * 86400000).toISOString().slice(0, 10);
    const counted = { dau: sourceContributors(api.last_day, api.last_day), wau: sourceContributors(back(6), api.last_day),
      mau: sourceContributors(back(29), api.last_day) };
    check(api.members.contributors_day.value === counted.dau && api.members.contributors_week.value === counted.wau &&
      api.members.contributors_month.value === counted.mau && ui['analytics-members-mau'].value === String(counted.mau) &&
      api.members.contributors_month.change === null,
    `#1033 AC-01: DAU/WAU/MAU are distinct over each window, equal SQL and are not compared (${JSON.stringify(counted)})`);
    const rows30 = await dayRows(staff);
    const apiDays = new Map(api.views.days.map((d) => [d.day, d.views]));
    const badDays = rows30.filter((row) => {
      const d = apiDays.get(row.day);
      if (!d || d.status.state !== row.state) return true;
      if (VALUE_STATES.includes(row.state)) return row.value !== String(month.get(row.day)) || d.value !== month.get(row.day) ||
        (row.state === 'partial') !== row.cell.startsWith('thiếu một phần · ');
      return row.value !== null || row.cell !== LABELS[row.state];
    });
    check(rows30.length === 30 && badDays.length === 0 && rows30.some((r) => r.state === 'not_collected') && rows30.some((r) => r.state === 'partial'),
      `#1030 AC-02: 30 days in a table: days before counting read “Chưa có dữ liệu”, the first day is partial, the rest equal SQL${badDays.length ? ` (${JSON.stringify(badDays.slice(0, 3))})` : ''}`);
    await noOverflow(staff, '30 days with its day table', check);

    await choose(staff, 'today');
    api = (await call(staff, `${OVERVIEW}?period=today`)).body;
    ui = await tiles(staff);
    sameTiles(ui, api, 'today', check);
    sameGroups(await groupTables(staff), api, 'today', check);
    const today = sourceDays(api.first_day, api.last_day).get(api.first_day);
    check(VALUE_STATES.includes(api.views.site.status.state) && api.views.site.value === today &&
      ui['analytics-views-site'].change === 'Tạm tính, không so sánh' &&
      (await facts(staff)) === `Hôm nay: ${vnDay(api.first_day)} | Tạm tính tới mốc cập nhật của từng nguồn, không so sánh`,
    `#1030 AC-02: Hôm nay is provisional, not compared, and equals today's SQL sum (${today})`);

    // ---- AC-02: keyboard from Hệ thống at 390 px and 200% text --------------------------------
    await staff.goto(process.env.VINK_STAFF_ORIGIN + '/system');
    await waitOn(staff, "Boolean(document.getElementById('system-analytics-link'))", 'Hệ thống again');
    await staff.viewport(390, 844);
    await staff.eval("document.documentElement.style.fontSize = '200%'");
    try {
      await staff.eval("document.getElementById('system-analytics-link').focus()");
      await staff.key('Enter');
      await waitOn(staff, `location.pathname === '/system/analytics' && ${shown('7d')}`, 'keyboard opens Thống kê');
      const focusPath = [];
      const active = () => staff.eval('document.activeElement?.id || document.activeElement?.tagName');
      const tabTo = async () => { await staff.key('Tab'); focusPath.push(await active()); };
      focusPath.push(await active());
      await tabTo();
      await tabTo();
      await tabTo();
      await staff.key('ArrowRight');
      await waitOn(staff, shown('30d'), 'arrow chooses 30 days');
      focusPath.push(await active());
      await staff.key('ArrowRight');
      await waitOn(staff, shown('today'), 'arrow chooses today');
      await staff.key('ArrowLeft');
      await staff.key('ArrowLeft');
      await waitOn(staff, shown('7d'), 'arrows come back to 7 days');
      await tabTo();
      await staff.key('ArrowRight');
      await waitOn(staff, "Boolean(document.getElementById('analytics-responses')) && !document.getElementById('analytics-views')", 'arrow opens Cộng đồng');
      focusPath.push(await active());
      check(JSON.stringify(focusPath) === JSON.stringify(['main', 'analytics-back', 'analytics-read', 'analytics-period-7d', 'analytics-period-30d',
        'analytics-tab-works', 'analytics-tab-community']),
        `#1030 AC-02: keyboard reaches back link, Đọc lại, period radios and tabs in order; arrows switch the period and the tab (${focusPath.join(' → ')})`);
      await staff.key('ArrowLeft');
      await waitOn(staff, "Boolean(document.getElementById('analytics-views'))", 'arrow comes back to Tác phẩm');
      await staff.eval("document.getElementById('analytics-read').focus()");
      await staff.key('Enter');
      await waitOn(staff, shown('7d'), 'Đọc lại by keyboard');
      const fits = await staff.eval('document.documentElement.scrollWidth <= innerWidth');
      const readable = await staff.eval(`(() => {
        const site = document.getElementById('analytics-views-site');
        const facts = document.getElementById('analytics-period-facts');
        return Boolean(site?.getClientRects().length && facts?.getClientRects().length) &&
          getComputedStyle(document.documentElement).fontSize === '32px';
      })()`);
      check(fits && readable, '#1030 AC-02: at 390 px and 200% text the period, numbers and update times stay on screen without horizontal scroll');
    } finally {
      await staff.eval("document.documentElement.style.fontSize = ''");
      await staff.viewport(1440, 900);
    }
    await noOverflow(staff, '7 days with its day table', check);
    await capture(staff, 'thong-ke-7d', check);
    await choose(staff, '30d');
    await capture(staff, 'thong-ke-30d-partial', check);
    check(await storageIsEmpty(staff), '#1030 AC-04: localStorage, sessionStorage and IndexedDB of the Admin origin stay empty');

    // ---- AC-03: a late source keeps its last numbers and says why; the job switched off -------
    await productToStaff(product, staff, logDir, cli, check);
    assert.ok(Number(sql('SELECT count(*) FROM reputation_events')) > 0, 'event still pending before held lock');
    const late = await failedPass(logDir, true);
    check(sql('SELECT count(*) FROM reputation_events') === '0', '#1036: the reputation worker drained its event despite the analytics lock');
    check(late.failure === 'lock' && Boolean(late.watermark), '#1030 setup: a later pass failed on a lock, keeping its watermark');
    await readAgain(staff, '30d');
    api = (await call(staff, `${OVERVIEW}?period=30d`)).body;
    ui = await tiles(staff);
    sameTiles(ui, api, '30 days after a failed pass', check);
    // The App names a source's failure only beside a number it left old or missing; this one is fresh.
    check(api.views.site.status.state === 'partial' && !api.views.site.status.reason &&
      ui['analytics-views-site'].value === String(monthTotal) &&
      ui[ACCOUNTS].state === 'observed' &&
      BLOCK_TILES.responses.every((id) => VALUE_STATES.includes(ui[id].state)) &&
      CONTRIBUTOR_COUNTS.every((id) => VALUE_STATES.includes(ui[id].state)),
    '#1030 AC-03: after a failed pass the last numbers stay, still fresh so without a reason; other blocks unchanged');
    sameGroups(await groupTables(staff), api, '30 days after a failed pass', check);

    // A late source: the last complete pass older than STALE_AFTER (15 min). The watermark moves
    // back, never forward, and stays within today (Vietnam) so yesterday remains whole.
    const sinceMidnight = (Date.now() + 7 * 3600e3) % 86400e3;
    if (sinceMidnight < 17 * 60e3) await sleep(17 * 60e3 - sinceMidnight);
    sql(`UPDATE analytics_source_state SET watermark = least(watermark, now() - interval '16 minutes') WHERE source = 'views';`);
    await choose(staff, '7d');
    api = (await call(staff, `${OVERVIEW}?period=7d`)).body;
    ui = await tiles(staff);
    sameTiles(ui, api, '7 days, source late', check);
    sameGroups(await groupTables(staff), api, '7 days, source late', check);
    const lateStatus = api.views.site.status;
    check(lateStatus.state === 'stale' && lateStatus.reason === 'source_lock' && ui['analytics-views-site'].state === 'stale' &&
      ui['analytics-views-site'].value === String(weekTotal) &&
      ui['analytics-views-site'].said.includes(`Số cũ, cập nhật lúc ${vnTime(lateStatus.as_of)}`) &&
      ui['analytics-views-site'].said.includes('Lượt tổng hợp gần nhất không lấy được khóa kịp.') &&
      ui['analytics-content-new-works'].state === 'stale' && api.views.by_form.status.state === 'stale',
    '#1030 AC-03: a late source keeps its number, says “Số cũ, cập nhật lúc …” and names the failed pass; other blocks unchanged');
    await capture(staff, 'thong-ke-7d-stale', check);

    const off = await workerUntil(logDir, { VINK_WORKER_ANALYTICS: 'disabled' }, (s) => s.disabled, 'the job switched off');
    check(off.disabled, '#1030 setup: the worker recorded the analytics job as switched off');
    const other = sql("SELECT md5('vink-1030:work15')::uuid");
    const path = `/api/v1/works/${other}`;
    await checkProduct(product, other, check, 'job disabled');
    await endorse(product, path, sql("SELECT md5('vink-1030:rev15')::uuid"));
    assert.ok(Number(sql('SELECT count(*) FROM reputation_events')) > 0);
    await workerUntil(logDir, { VINK_WORKER_ANALYTICS: 'disabled', VINK_WORKER_REPUTATION: 'enabled' },
      (s) => s.disabled && sql('SELECT count(*) FROM reputation_events') === '0', 'independent reputation consumer');
    check(sourceState().watermark === off.watermark, '#1036: Reader, endorsement and reputation progress with analytics disabled');
    await choose(staff, '30d');
    api = (await call(staff, `${OVERVIEW}?period=30d`)).body;
    ui = await tiles(staff);
    sameTiles(ui, api, '30 days, job off', check);
    sameGroups(await groupTables(staff), api, '30 days, job off', check);
    const jobOff = await offNotice(staff);
    check(['analytics-views', 'analytics-content', 'analytics-responses'].every((block) => ui.off[block] === 'job_disabled') &&
      !ui.off['analytics-search'] && ui['analytics-search-empty'] && jobOff.tiles === 0 && jobOff.tabs === true && jobOff.reading === '30d' &&
      jobOff.text.includes('Tổng hợp số liệu đang tắt') && jobOff.text.includes(`Lần cập nhật gần nhất: ${vnTime(api.views.site.status.as_of)}.`),
    `#1030 AC-03: a job switched off is one notice per tab with its reason and last update, no number; search keeps its own source (${JSON.stringify({ ...jobOff, off: ui.off })})`);
    await capture(staff, 'thong-ke-job-disabled', check);

    // Rebuild from the owners, including the Thấm committed during downtime.
    await workerUntil(logDir, { VINK_WORKER_ANALYTICS: 'enabled' },
      (s) => !s.disabled && !s.failure && s.watermark !== off.watermark && s.responses !== off.responses &&
        s.contributors !== off.contributors && s.accounts !== off.accounts, 'all sources after restart');
    await readAgain(staff, '30d');
    api = (await call(staff, `${OVERVIEW}?period=30d`)).body;
    const top = api.responses.top_endorsed;
    const expected = [...sourceDays(api.first_day, api.last_day).values()].reduce((sum, n) => sum + n, 0);
    check(top.status.state === 'observed' && top.top.length === 1 && top.top[0].work_id === other &&
      top.top[0].value === 1 && api.views.site.value === expected && expected < monthTotal &&
      sql("SELECT work_id FROM analytics_top_works WHERE board='endorsed'") === other &&
      await endorsedRow(staff, other) === '1',
    '#1036: restart catches up the new endorsement and drops the old candidate and hidden views');
    sameTiles(await tiles(staff), api, '30 days after restart', check);

    // ---- AC-04: signing out removes the numbers -------------------------------------------------
    await staff.goto(process.env.VINK_STAFF_ORIGIN + '/system');
    await waitOn(staff, "Boolean(document.getElementById('staff-logout'))", 'logout control');
    await staff.click('#staff-logout');
    await waitOn(staff, "document.querySelector('#admin-session')?.dataset.state !== 'active'", 'signed out');
    await staff.goto(process.env.VINK_STAFF_ORIGIN + '/system/analytics');
    await waitOn(staff, "Boolean(document.getElementById('staff-sign-in-email'))", 'sign-in gate on Thống kê');
    check(await staff.eval("!document.getElementById('analytics-page') && !document.getElementById('analytics-blocks')"),
      '#1030 AC-04: after signing out, Thống kê shows the sign-in gate and no number');
    await staffSignInFull(staff, account, ctx, 'staff mot again');
  } finally { await wire.close(); }

  // ---- AC-04: a seat lost while a read is in flight restores nothing ---------------------------
  await staff.goto(process.env.VINK_STAFF_ORIGIN + '/system/analytics');
  await waitOn(staff, shown('7d'), 'Thống kê before the seat loss');
  const held = new Wire(staff);
  const tab = await openPage(browserContextId);
  try {
    held.holdResponse = { method: 'GET', suffix: OVERVIEW };
    await held.enable(['*' + OVERVIEW + '*']);
    await staff.click('#analytics-read');
    await held.heldAnswer();
    cli('admin', 'remove', principal, `${REASON} seat loss`);
    await tab.goto(process.env.VINK_STAFF_ORIGIN + '/system');
    await waitOn(tab, "document.querySelector('#admin-session')?.dataset.state === 'ineligible'", 'second tab sees the lost seat');
    await tab.eval("(() => { const c = new BroadcastChannel('vink-admin-session'); c.postMessage('changed'); c.close(); })()");
    await waitOn(staff, "document.querySelector('#admin-session')?.dataset.state === 'ineligible'", 'first tab drops the Staff shell');
    await held.releaseAnswer();
    await frame(staff);
    await sleep(300);
    check(await staff.eval("!document.getElementById('analytics-page') && !document.getElementById('analytics-blocks')"),
      '#1030 AC-04: after the seat is lost a late overview answer restores no number');
  } finally {
    await held.close();
    cli('admin', 'add', principal, `${REASON} restore`);
  }
}

async function offPhase({ page, check, openPage, ctx }) {
  console.log('Vink Admin Thống kê with serving off and a traffic link (#1030):');
  const { staff } = await signedInStaff(page, openPage, ctx, 'tat');
  await openFromSystem(staff);
  for (const period of ['7d', '30d', 'today']) {
    if (period !== '7d') await choose(staff, period);
    const api = (await call(staff, `${OVERVIEW}?period=${period}`)).body;
    const ui = await tiles(staff);
    sameTiles(ui, api, `${period}, serving off`, check);
    sameGroups(await groupTables(staff), api, `${period}, serving off`, check);
    const servingOff = await offNotice(staff);
    check(api.views.site.status.reason === 'serving_disabled' && Object.values(TAB_BLOCKS).flat().every((block) => ui.off[block] === 'serving_disabled') &&
      servingOff.tiles === 0 && servingOff.tabs === false && servingOff.reading === period && !/\d/.test(servingOff.text) &&
      servingOff.text.includes('Máy chủ đang tắt phục vụ số Thống kê'),
    `#1030 AC-03 ${period}: VINK_STAFF_ANALYTICS=disabled is one notice with its reason, no number and no tab (${JSON.stringify(servingOff)})`);
    const link = await staff.eval(`(() => {
      const a = document.querySelector('#analytics-traffic a');
      return a && { href: a.getAttribute('href'), target: a.target, rel: a.rel, text: a.textContent.trim(),
        region: document.getElementById('analytics-traffic').innerText };
    })()`);
    check(api.traffic.dashboard_url === TRAFFIC && link?.href === TRAFFIC && link.target === '_blank' &&
      link.rel === 'noopener noreferrer' && link.text.includes('Mở dashboard traffic') && link.text.includes('(mở tab mới)') &&
      link.region.includes('không phải số độc giả'),
    `#1030 Q09 ${period}: the configured https dashboard opens in a new tab with rel="noopener noreferrer" and carries no number`);
  }
  await noOverflow(staff, 'serving off with the traffic link', check);
  await capture(staff, 'thong-ke-serving-off', check);
  check(await storageIsEmpty(staff), '#1030 AC-04: serving off, the Admin origin keeps no browser storage');
}
