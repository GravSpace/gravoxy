/**
 * A DOM audit, run in a real browser against the real build.
 *
 * This checks the properties the design docs claim, rather than eyeballing a
 * screenshot: tap target size, heading order, contrast of text against its own
 * background, focus visibility, and horizontal overflow at 320px.
 *
 * It walks the app through bootstrap, login, and each screen so every state is
 * measured, not just the first paint.
 */
import { createRequire } from 'node:module';

// puppeteer-core lives in web/node_modules; resolve it from there so the
// scripts run from the repository root with no second install.
const require = createRequire(new URL('../web/package.json', import.meta.url));
const puppeteer = require('puppeteer-core');

const CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const BASE = process.env.GRAVOXY_BASE ?? 'http://127.0.0.1:8787';
const EMAIL = process.env.GRAVOXY_EMAIL ?? 'operator@gravoxy.local';
const DISPLAY_NAME = process.env.GRAVOXY_NAME ?? 'Operator';
const PASS = process.env.GRAVOXY_PASS ?? 'a-long-enough-pass';

const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: 'shell',
  args: ['--no-sandbox', '--disable-gpu'],
});

const page = await browser.newPage();
const consoleErrors = [];
page.on('console', (m) => {
  if (m.type() === 'error') consoleErrors.push(m.text());
});
page.on('pageerror', (e) => consoleErrors.push(`pageerror: ${e.message}`));

const findings = [];
function fail(kind, detail) {
  findings.push({ kind, detail });
}

/** Parse a CSS colour into [r,g,b,a]. Handles rgb(), rgba(), and plain hex. */
function parseColor(input) {
  const value = input.trim();
  const rgb = value.match(/^rgba?\(([^)]+)\)$/);
  if (rgb) {
    const parts = rgb[1].split(/[,/\s]+/).filter(Boolean).map(Number);
    return [parts[0] ?? 0, parts[1] ?? 0, parts[2] ?? 0, parts[3] ?? 1];
  }
  const hex = value.match(/^#([0-9a-f]{3,8})$/i);
  if (hex) {
    const h = hex[1];
    if (h.length === 3) {
      return [
        parseInt(h[0] + h[0], 16),
        parseInt(h[1] + h[1], 16),
        parseInt(h[2] + h[2], 16),
        1,
      ];
    }
    if (h.length === 6) {
      return [
        parseInt(h.slice(0, 2), 16),
        parseInt(h.slice(2, 4), 16),
        parseInt(h.slice(4, 6), 16),
        1,
      ];
    }
  }
  return null;
}

function relativeLuminance([r, g, b]) {
  const channel = (c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

function contrast(a, b) {
  const la = relativeLuminance(a);
  const lb = relativeLuminance(b);
  const [hi, lo] = la > lb ? [la, lb] : [lb, la];
  return (hi + 0.05) / (lo + 0.05);
}

/** Walk up the tree for the first opaque background. */
async function resolveBackground(el) {
  return page.evaluate((node) => {
    let current = node;
    while (current) {
      const bg = getComputedStyle(current).backgroundColor;
      if (bg && bg !== 'rgba(0, 0, 0, 0)' && bg !== 'transparent') return bg;
      current = current.parentElement;
    }
    return getComputedStyle(document.documentElement).backgroundColor;
  }, el);
}

async function auditTextContrast(label) {
  const targets = await page.$$('body *');
  let checked = 0;
  for (const el of targets) {
    const info = await page.evaluate((node) => {
      const style = getComputedStyle(node);
      // Only elements that own text, not containers.
      const ownText = Array.from(node.childNodes)
        .filter((n) => n.nodeType === Node.TEXT_NODE)
        .map((n) => n.textContent.trim())
        .join(' ')
        .trim();
      if (!ownText) return null;
      if (style.visibility === 'hidden' || style.display === 'none') return null;
      if (style.opacity === '0') return null;
      const rect = node.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return null;
      return {
        text: ownText.slice(0, 40),
        color: style.color,
        fontSize: parseFloat(style.fontSize),
        fontWeight: style.fontWeight,
        tag: node.tagName.toLowerCase(),
      };
    }, el);
    if (!info) continue;
    const fg = parseColor(info.color);
    if (!fg) continue;
    const bgRaw = await resolveBackground(el);
    const bg = parseColor(bgRaw);
    if (!bg) continue;
    const ratio = contrast(fg, bg);
    const large = info.fontSize >= 24 || (info.fontSize >= 18.66 && Number(info.fontWeight) >= 700);
    const min = large ? 3 : 4.5;
    checked += 1;
    if (ratio < min) {
      fail(
        'contrast',
        `${label}: <${info.tag}> "${info.text}" ${ratio.toFixed(2)}:1 (min ${min}) fg=${info.color} bg=${bgRaw}`,
      );
    }
  }
  return checked;
}

async function auditTapTargets(label) {
  const controls = await page.$$('button, a, input, select, textarea, [role="button"]');
  for (const control of controls) {
    const box = await page.evaluate((node) => {
      const style = getComputedStyle(node);
      if (style.visibility === 'hidden' || style.display === 'none') return null;
      if (node.closest('[hidden]')) return null;
      // Visually hidden until focused (the skip link pattern) or non-tabbable ARIA-hidden helper inputs (e.g. ui-sdk Switch native sync input).
      if (node.classList.contains('sr-only')) return null;
      if (node.getAttribute('aria-hidden') === 'true' && node.tabIndex < 0) return null;
      const rect = node.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) return null;
      // Inline links inside a paragraph are exempt: WCAG 2.5.8 excludes them.
      const inText = node.tagName === 'A' && node.closest('p, li, td') !== null;
      const label = node.closest('label');
      const labelBig =
        label !== null && label.getBoundingClientRect().height >= 44;
      return {
        w: rect.width,
        h: rect.height,
        inText,
        labelBig,
        tag: node.tagName.toLowerCase(),
        text: (node.textContent ?? '').trim().slice(0, 30),
      };
    }, control);
    if (!box || box.inText || box.labelBig) continue;
    if (box.h < 44 || box.w < 24) {
      fail('tap-target', `${label}: <${box.tag}> "${box.text}" is ${box.w.toFixed(0)}x${box.h.toFixed(0)}`);
    }
  }
}

async function auditHeadings(label) {
  const levels = await page.evaluate(() =>
    Array.from(document.querySelectorAll('h1,h2,h3,h4,h5,h6')).map((h) => ({
      level: Number(h.tagName[1]),
      text: h.textContent.trim().slice(0, 40),
    })),
  );
  let previous = 0;
  let h1 = 0;
  for (const heading of levels) {
    if (heading.level === 1) h1 += 1;
    if (previous !== 0 && heading.level > previous + 1) {
      fail('heading-order', `${label}: jumped h${previous} -> h${heading.level} at "${heading.text}"`);
    }
    previous = heading.level;
  }
  if (h1 !== 1) {
    fail('heading-count', `${label}: found ${h1} h1 elements (expected exactly 1)`);
  }
}

async function auditFocus(label) {
  if (label === 'host-editor') {
    await page.keyboard.press('Tab');
    const first = await page.evaluate(() => {
      const el = document.activeElement;
      if (!el) return null;
      const style = getComputedStyle(el);
      return {
        tag: el.tagName.toLowerCase(),
        inDialog: el.closest('[data-slot="dialog-content"]') !== null,
        outlineWidth: style.outlineWidth,
        outlineStyle: style.outlineStyle,
      };
    });
    if (!first || !first.inDialog) {
      fail('focus-trap', `${label}: focus escaped dialog (${first?.tag})`);
      return;
    }
    if (first.outlineStyle === 'none' || parseFloat(first.outlineWidth) < 1) {
      fail('focus-ring', `${label}: dialog focus target <${first.tag}> has no visible outline`);
    }
    return;
  }

  // Tab once from the top: reset focus cursor to <body> so Tab reaches the skip link first.
  await page.evaluate(() => {
    document.body.tabIndex = -1;
    document.body.focus();
  });
  await page.keyboard.press('Tab');
  await page.evaluate(() => document.body.removeAttribute('tabindex'));
  const first = await page.evaluate(() => {
    const el = document.activeElement;
    if (!el) return null;
    const style = getComputedStyle(el);
    return {
      tag: el.tagName.toLowerCase(),
      text: (el.textContent ?? '').trim().slice(0, 40),
      outlineWidth: style.outlineWidth,
      outlineStyle: style.outlineStyle,
    };
  });
  if (!first) {
    fail('focus', `${label}: nothing received focus on first Tab`);
    return;
  }
  if (first.outlineStyle === 'none' || parseFloat(first.outlineWidth) < 1) {
    fail('focus-ring', `${label}: first focus target <${first.tag}> has no visible outline (${first.outlineStyle} ${first.outlineWidth})`);
  }
  if (label !== 'setup' && label !== 'login' && !first.text.toLowerCase().includes('lompat')) {
    fail('skip-link', `${label}: first Tab reached "${first.text}", not the skip link`);
  }
}

async function clearFocus() {
  await page.evaluate(() => {
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    window.scrollTo(0, 0);
  });
  await new Promise((r) => setTimeout(r, 120));
}

async function auditOverflow(label) {
  const dims = await page.evaluate(() => ({
    scrollW: document.documentElement.scrollWidth,
    clientW: document.documentElement.clientWidth,
  }));
  if (dims.scrollW > dims.clientW + 1) {
    fail('overflow', `${label}: horizontal overflow ${dims.scrollW} > ${dims.clientW}`);
  }
}

async function auditImages(label) {
  const missing = await page.evaluate(() =>
    Array.from(document.querySelectorAll('img')).filter((i) => !i.hasAttribute('alt')).length,
  );
  if (missing > 0) fail('img-alt', `${label}: ${missing} img without alt`);
}

async function fullAudit(label, widths = [1440, 768, 390, 320]) {
  for (const width of widths) {
    await page.setViewport({ width, height: 900 });
    await new Promise((r) => setTimeout(r, 250));
    await auditOverflow(`${label}@${width}`);
  }
  await page.setViewport({ width: 1440, height: 900 });
  await new Promise((r) => setTimeout(r, 250));
  const checked = await auditTextContrast(`${label}@1440`);
  await auditTapTargets(`${label}@1440`);
  await auditHeadings(label);
  await clearFocus();
  await auditFocus(label);
  await clearFocus();
  await auditImages(label);
  console.log(`✓ ${label} — ${checked} text nodes measured`);
}

// ---------------------------------------------------------------- run

await page.setViewport({ width: 1440, height: 900 });
await page.goto(BASE, { waitUntil: 'networkidle0' });
await new Promise((r) => setTimeout(r, 500));

const isSetup = await page.evaluate(() =>
  document.body.innerText.includes('Siapkan administrator'),
);

async function clickNav(labelText) {
  await page.evaluate((lbl) => {
    const btn = Array.from(document.querySelectorAll('nav button')).find(
      (b) => b.textContent.trim() === lbl,
    );
    btn?.click();
  }, labelText);
  await new Promise((r) => setTimeout(r, 450));
}

if (isSetup) {
  await fullAudit('setup');
  await page.type('#setup-email', EMAIL);
  await page.type('#setup-name', DISPLAY_NAME);
  await page.type('#setup-password', PASS);
  await page.type('#setup-confirm', PASS);
  await page.click('button[type="submit"]');
  await page.waitForFunction(
    () => !document.body.innerText.includes('Siapkan administrator'),
    { timeout: 15000 },
  );
  await new Promise((r) => setTimeout(r, 800));
} else {
  await fullAudit('login');
  await page.type('#login-email', EMAIL);
  await page.type('#login-password', PASS);
  await page.click('button[type="submit"]');
  await page.waitForFunction(
    () => !document.body.innerText.includes('Masuk ke Gravoxy'),
    { timeout: 15000 },
  );
  await new Promise((r) => setTimeout(r, 800));
}

const afterLogin = await page.evaluate(() => document.body.innerText.slice(0, 200));
console.log('--- after login ---');
console.log(afterLogin);

if (afterLogin.includes('Masuk ke Gravoxy')) {
  fail('login', 'login did not succeed');
} else {
  await fullAudit('dashboard');

  await clickNav('Hosts');
  await fullAudit('hosts');

  await clickNav('Access Lists');
  await fullAudit('access-lists');

  await clickNav('Certificates');
  await fullAudit('certificates');

  await clickNav('Users');
  await fullAudit('users');

  await clickNav('Audit Logs');
  await fullAudit('audit');

  await clickNav('Logs');
  await fullAudit('logs');

  await clickNav('Settings');
  await fullAudit('settings');

  // Return to Hosts and inspect the Host modal dialog.
  await clickNav('Hosts');
  await page.evaluate(() => {
    const btn = Array.from(document.querySelectorAll('button')).find(
      (b) => b.textContent.trim() === 'Tambah host',
    );
    btn?.click();
  });
  await new Promise((r) => setTimeout(r, 400));
  await fullAudit('host-editor');
  await page.keyboard.press('Escape');
  await new Promise((r) => setTimeout(r, 200));
}

// Dark mode pass: verify both prefers-color-scheme: dark AND manual theme="dark".
await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: 'dark' }]);
await new Promise((r) => setTimeout(r, 300));
await auditTextContrast('dark-system@1440');

await page.evaluate(() => {
  document.documentElement.setAttribute('data-theme', 'dark');
});
await new Promise((r) => setTimeout(r, 200));
await auditTextContrast('dark-manual@1440');

// Reduced motion must not hide anything.
await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
await new Promise((r) => setTimeout(r, 200));
const hidden = await page.evaluate(
  () =>
    Array.from(document.querySelectorAll('main *')).filter((el) => {
      const s = getComputedStyle(el);
      return s.opacity === '0' && el.getBoundingClientRect().height > 0;
    }).length,
);
if (hidden > 0) fail('reduced-motion', `${hidden} elements invisible under reduced motion`);

console.log('\n--- CONSOLE ERRORS ---');
console.log(consoleErrors.length ? consoleErrors.join('\n') : 'none');

console.log('\n--- FINDINGS ---');
if (findings.length === 0) {
  console.log('none');
} else {
  for (const f of findings) console.log(`[${f.kind}] ${f.detail}`);
}

await browser.close();
process.exit(findings.length === 0 ? 0 : 1);
