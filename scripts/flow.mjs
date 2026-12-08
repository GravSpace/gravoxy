/**
 * Functional walk-through of the real app against the real server.
 *
 * The point is to prove the flow the docs promise actually works when clicked,
 * not just when curled: draft -> save revision -> review diff -> apply -> traffic
 * served. Any step that silently no-ops fails the run.
 */
import { createRequire } from 'node:module';

// puppeteer-core lives in web/node_modules; resolve it from there so the
// scripts run from the repository root with no second install.
const require = createRequire(new URL('../web/package.json', import.meta.url));
const puppeteer = require('puppeteer-core');
import http from 'node:http';

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const BASE = process.env.GRAVOXY_BASE ?? 'http://127.0.0.1:8787';
const PROXY = process.env.GRAVOXY_PROXY ?? 'http://127.0.0.1:8088';
const UPSTREAM = process.env.GRAVOXY_UPSTREAM ?? 'http://127.0.0.1:8080';
const EMAIL = process.env.GRAVOXY_EMAIL ?? 'operator@gravoxy.local';
const DISPLAY_NAME = process.env.GRAVOXY_NAME ?? 'Operator';
const PASS = process.env.GRAVOXY_PASS ?? 'a-long-enough-pass';

const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: 'shell',
  args: ['--no-sandbox', '--disable-gpu'],
});
const page = await browser.newPage();
const errors = [];
page.on('console', (m) => {
  if (m.type() === 'error') errors.push(m.text());
});
page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));

const steps = [];
function ok(label, detail = '') {
  steps.push(`✓ ${label}${detail ? ` — ${detail}` : ''}`);
}
function bad(label, detail = '') {
  steps.push(`✗ ${label}${detail ? ` — ${detail}` : ''}`);
  process.exitCode = 1;
}

const text = () => page.evaluate(() => document.body.innerText);

/**
 * Request the proxy with a chosen Host header.
 *
 * `fetch` forbids overriding Host (it is a forbidden header name), so the harness
 * uses node:http directly. This is a restriction of the test client, not of Gravoxy.
 */
function proxyGet(hostHeader, path = '/') {
  const u = new URL(PROXY);
  return new Promise((resolve) => {
    const req = http.request(
      { host: u.hostname, port: Number(u.port), path, method: 'GET', headers: { Host: hostHeader } },
      (res) => {
        let body = '';
        res.on('data', (c) => (body += c));
        res.on('end', () => resolve({ status: res.statusCode, headers: res.headers, body }));
      },
    );
    req.on('error', () => resolve({ status: 0, headers: {}, body: '' }));
    req.end();
  });
}

async function clickNav(labelText) {
  await page.evaluate((lbl) => {
    Array.from(document.querySelectorAll('nav button'))
      .find((b) => b.textContent.trim() === lbl)
      ?.click();
  }, labelText);
  await new Promise((r) => setTimeout(r, 450));
}

await page.setViewport({ width: 1440, height: 900 });
await page.goto(BASE, { waitUntil: 'networkidle0' });
await new Promise((r) => setTimeout(r, 600));

// Sign in (the admin was created by the audit run).
if ((await text()).includes('Siapkan administrator')) {
  await page.type('#setup-email', EMAIL);
  await page.type('#setup-name', DISPLAY_NAME);
  await page.type('#setup-password', PASS);
  await page.type('#setup-confirm', PASS);
  await page.click('button[type="submit"]');
  await page.waitForFunction(
    () => !document.body.innerText.includes('Siapkan administrator'),
    { timeout: 15000 },
  );
  ok('bootstrap lewat UI');
} else if ((await text()).includes('Masuk ke Gravoxy')) {
  await page.type('#login-email', EMAIL);
  await page.type('#login-password', PASS);
  await page.click('button[type="submit"]');
  await page.waitForFunction(
    () => !document.body.innerText.includes('Masuk ke Gravoxy'),
    { timeout: 15000 },
  );
  ok('login lewat UI');
} else {
  ok('sudah masuk');
}
await new Promise((r) => setTimeout(r, 600));

// Navigate to Hosts screen from Dashboard.
await clickNav('Hosts');

// Open the editor and add a host.
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.trim() === 'Tambah host')
    ?.click();
});
await page.waitForSelector('#host-hostname', { timeout: 5000 });
ok('editor host terbuka');

await page.type('#host-hostname', 'app.test.internal');
await page.type('#host-upstream', UPSTREAM);
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Tambahkan ke draf'))
    ?.click();
});
await new Promise((r) => setTimeout(r, 300));

const draftVisible = await page.evaluate(() =>
  document.body.innerText.includes('app.test.internal'),
);
draftVisible ? ok('host masuk ke draf') : bad('host tidak muncul di draf');

// Validation check: a bad upstream must be refused before any request.
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.trim() === 'Tambah host')
    ?.click();
});
await page.waitForSelector('#host-hostname', { timeout: 5000 });
await page.type('#host-hostname', 'bad.test.internal');
await page.type('#host-upstream', 'ftp://nope');
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Tambahkan ke draf'))
    ?.click();
});
await new Promise((r) => setTimeout(r, 300));
const refused = await text();
refused.includes('harus dimulai dengan http://') || refused.includes('harus dimulai dengan')
  ? ok('upstream tidak valid ditolak di form')
  : bad('upstream tidak valid lolos validasi form');
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.trim() === 'Batal')
    ?.click();
});

// Save the revision: this must NOT change traffic.
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Simpan revisi'))
    ?.click();
});
await page.waitForFunction(
  () => document.body.innerText.includes('Tinjau selisih sebelum menerapkan'),
  { timeout: 10000 },
);
const reviewText = await text();
reviewText.includes('+ app.test.internal')
  ? ok('selisih ditampilkan sebelum diterapkan')
  : bad('selisih tidak menampilkan host baru');

// Before applying, the proxy must still serve nothing.
const before = await proxyGet('app.test.internal');
const beforeCode = before.status || 'no-response';
beforeCode === 503
  ? ok('revisi tersimpan belum melayani trafik', 'proxy=503')
  : bad('revisi tersimpan langsung mengubah trafik', `proxy=${beforeCode}`);

// Apply, through the AlertDialog confirmation dialog.
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.trim() === 'Terapkan revisi')
    ?.click();
});
await new Promise((r) => setTimeout(r, 400));
const dialogOpen = await page.evaluate(
  () => document.querySelector('[data-slot="alert-dialog-content"]') !== null,
);
dialogOpen ? ok('dialog konfirmasi muncul') : bad('dialog konfirmasi tidak muncul');
await page.evaluate(() => {
  const dialog = document.querySelector('[data-slot="alert-dialog-content"]');
  const btn = Array.from(dialog?.querySelectorAll('button') ?? []).find(
    (b) => b.textContent.trim() === 'Terapkan',
  );
  btn?.click();
});
await page.waitForFunction(
  () => document.body.innerText.includes('sedang melayani trafik'),
  { timeout: 15000 },
);
ok('revisi diterapkan lewat UI');

// Traffic must now be served.
await new Promise((r) => setTimeout(r, 500));
const after = await proxyGet('app.test.internal');
const body = after.body;
after.status === 200 && body.includes('ok-from-upstream')
  ? ok('trafik dilayani setelah apply', 'proxy=200')
  : bad('trafik tidak dilayani setelah apply', `status=${after.status}`);

// Unknown host still refused.
const unknown = await proxyGet('nope.test.internal');
unknown.status === 404
  ? ok('host tak dikenal ditolak', '404')
  : bad('host tak dikenal tidak ditolak', `status=${unknown.status}`);

// Add a Redirection Host and apply it.
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.trim() === 'Tambah host')
    ?.click();
});
await page.waitForSelector('#host-hostname', { timeout: 5000 });
await page.type('#host-hostname', 'redir.test.internal');
await page.click('#host-type');
await page.waitForSelector('[data-slot="select-content"]', { timeout: 5000 });
await page.evaluate(() => {
  const item = Array.from(document.querySelectorAll('[data-slot="select-item"]')).find((el) =>
    el.textContent?.includes('Redirection Host'),
  );
  item?.click();
});
await page.waitForSelector('#redir-domain', { timeout: 5000 });
await page.type('#redir-domain', 'example.org');
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Tambahkan ke draf'))
    ?.click();
});
await new Promise((r) => setTimeout(r, 300));
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Simpan revisi'))
    ?.click();
});
await page.waitForFunction(
  () => document.body.innerText.includes('Tinjau selisih sebelum menerapkan'),
  { timeout: 10000 },
);
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.trim() === 'Terapkan revisi')
    ?.click();
});
await new Promise((r) => setTimeout(r, 300));
await page.evaluate(() => {
  const dialog = document.querySelector('[data-slot="alert-dialog-content"]');
  Array.from(dialog?.querySelectorAll('button') ?? [])
    .find((b) => b.textContent.trim() === 'Terapkan')
    ?.click();
});
await page.waitForFunction(
  () => document.body.innerText.includes('redir.test.internal'),
  { timeout: 15000 },
);
await new Promise((r) => setTimeout(r, 400));
const redirRes = await proxyGet('redir.test.internal', '/docs');
redirRes.status === 301 && redirRes.headers.location === 'https://example.org/docs'
  ? ok('redirection host bekerja', `location=${redirRes.headers.location}`)
  : bad('redirection host gagal', `status=${redirRes.status} loc=${redirRes.headers.location}`);

// Access Lists screen: create an IP-allow ACL.
await clickNav('Access Lists');
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Tambah Access List'))
    ?.click();
});
await page.waitForSelector('#acl-name', { timeout: 5000 });
await page.type('#acl-name', 'Internal Test');
await page.type('input[aria-label="CIDR atau IP"]', '127.0.0.1/32');
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Simpan Access List'))
    ?.click();
});
await page.waitForFunction(
  () => document.body.innerText.includes('Internal Test'),
  { timeout: 10000 },
);
ok('access list dibuat lewat UI');

// Users screen: create a second operator user.
await clickNav('Users');
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Tambah User'))
    ?.click();
});
await page.waitForSelector('#user-email', { timeout: 5000 });
await page.type('#user-email', 'ops2@gravoxy.local');
await page.type('#user-name', 'Ops Dua');
await page.type('#user-password', 'ops-second-pass-123');
await page.evaluate(() => {
  Array.from(document.querySelectorAll('button'))
    .find((b) => b.textContent.includes('Simpan User'))
    ?.click();
});
await page.waitForFunction(
  () => document.body.innerText.includes('ops2@gravoxy.local'),
  { timeout: 10000 },
);
ok('user baru dibuat lewat UI');

// Audit Logs screen shows the activation and Serving revision.
await clickNav('Audit Logs');
await new Promise((r) => setTimeout(r, 700));
const activity = await text();
activity.includes('revision.activate')
  ? ok('audit mencatat aktivasi')
  : bad('audit tidak mencatat aktivasi');
await page.evaluate(() => {
  Array.from(document.querySelectorAll('[role="tab"]'))
    .find((b) => b.textContent.includes('Riwayat Revisi'))
    ?.click();
});
await new Promise((r) => setTimeout(r, 300));
const revText = await text();
revText.includes('Serving') ? ok('revisi aktif ditandai') : bad('revisi aktif tidak ditandai');

// Settings screen shows operator policy.
await clickNav('Settings');
await new Promise((r) => setTimeout(r, 500));
const settingsText = await text();
settingsText.includes('GRAVOXY_UPSTREAM_NETWORKS')
  ? ok('settings menampilkan kebijakan env')
  : bad('settings tidak menampilkan kebijakan env');

// Reloading the browser tab must keep the authenticated session & active screen.
await page.reload({ waitUntil: 'networkidle0' });
await new Promise((r) => setTimeout(r, 600));
const afterReload = await text();
afterReload.includes('GRAVOXY_UPSTREAM_NETWORKS') && !afterReload.includes('Masuk ke Gravoxy')
  ? ok('sesi dan halaman tetap bertahan setelah refresh')
  : bad('refresh mengembalikan ke halaman login');

console.log(steps.join('\n'));
console.log('\n--- CONSOLE ERRORS ---');
console.log(errors.length ? errors.join('\n') : 'none');
if (errors.length) process.exitCode = 1;

await browser.close();
