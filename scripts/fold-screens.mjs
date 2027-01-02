#!/usr/bin/env node
// UI screenshot tour for the StreamDeck Android client.
//
// Drives the WebView over Chrome DevTools Protocol through ADB, rotates the
// device for each page, scrolls long pages, and captures clean WebView
// screenshots (no notification banners or system chrome) into fold-screens/.
//
// Usage:
//   node scripts/fold-screens.mjs                         # all pages, both orientations
//   node scripts/fold-screens.mjs --page settings --orientation portrait --no-scroll
//   node scripts/fold-screens.mjs --pages deck,layout-manager --device emulator-5554
//   node scripts/fold-screens.mjs --help
//
// Output folder is wiped at the start of every run (validation prevents
// deleting the repo root, home directory or filesystem root).

import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const execFileAsync = promisify(execFile);
const SCRIPT_DIR = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(SCRIPT_DIR, '..');
const S25_SERIAL = 'R5CY42DCQAX';
const DEFAULT_SERVER_BY_TARGET = { [S25_SERIAL]: 'macOS' };
const PAGE_ORDER = [
  'deck',
  'settings',
  'profiles',
  'profile-editor',
  'import',
  'export',
  'delete-confirm',
  'layout-manager',
  'edit-key',
  'chooser',
  'picker',
];
const PAGE_ALIASES = {
  delete: 'delete-confirm',
  layout: 'layout-manager',
  editor: 'profile-editor',
  editkey: 'edit-key',
};

const HELP = `
StreamDeck UI screenshot tour (Android WebView over ADB/CDP)

Usage:
  node scripts/fold-screens.mjs [options]

Options:
  --device <serial>          ADB serial (default: S25 if connected, else emulator-5554).
                             Network/IP devices such as the TV are refused.
  --server <name>            Server card to pick when the app shows the server picker.
                             Default: "macOS" for the S25, "macOS QA" for the emulator.
  --page <name>              Capture one page (e.g. --page settings). May be repeated.
  --pages <a,b,c>            Capture these pages (default: all). "all" selects every page.
  --orientation <value>      portrait, landscape, or both (default: both).
  --orientations <a,b>       Alias for --orientation (comma-separated).
  --no-scroll                Capture only the top of each page (default scrolls long pages).
  --max-scroll-shots <n>     Max screenshots per page per orientation (default: 18).
  --max-horizontal-shots <n> Max extra shots for horizontally scrollable grids (default: 4).
  --out <dir>                Output folder (default: <repo>/fold-screens).
  --settle-ms <n>            Settle delay after navigation (default: 280).
  --scroll-delay-ms <n>      Settle delay after each scroll step (default: 150).
  --list-pages               Print page names and exit.
  --help                     Show this help.

Pages: ${PAGE_ORDER.join(', ')}
Aliases: ${Object.entries(PAGE_ALIASES).map(([a, b]) => `${a}=${b}`).join(', ')}

Examples:
  node scripts/fold-screens.mjs
  node scripts/fold-screens.mjs --page layout-manager --orientation landscape --no-scroll
  node scripts/fold-screens.mjs --pages deck,settings,chooser --orientation portrait
  node scripts/fold-screens.mjs --device emulator-5554 --server "macOS QA"

Every run replaces the output folder, including its manifest.json.
`;

function parseArgs(argv) {
  const opts = {
    device: 'auto',
    server: null,
    pages: null,
    orientation: 'both',
    scroll: true,
    maxScrollShots: 18,
    maxHorizontalShots: 4,
    out: path.join(REPO_ROOT, 'fold-screens'),
    settleMs: 280,
    scrollDelayMs: 150,
    help: false,
    listPages: false,
  };
  const setPage = (name) => {
    opts.pages ??= [];
    opts.pages.push(...String(name).split(',').map((s) => s.trim()).filter(Boolean));
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const next = () => {
      if (i + 1 >= argv.length) throw new Error(`Missing value for ${arg}`);
      return argv[++i];
    };
    switch (arg) {
      case '--help':
      case '-h':
        opts.help = true;
        break;
      case '--list-pages':
        opts.listPages = true;
        break;
      case '--device':
        opts.device = next();
        break;
      case '--server':
        opts.server = next();
        break;
      case '--page':
        setPage(next());
        break;
      case '--pages':
        setPage(next());
        break;
      case '--orientation':
      case '--orientations':
        opts.orientation = next();
        break;
      case '--no-scroll':
        opts.scroll = false;
        break;
      case '--max-scroll-shots':
        opts.maxScrollShots = Number(next());
        if (!Number.isInteger(opts.maxScrollShots) || opts.maxScrollShots < 1) {
          throw new Error('--max-scroll-shots must be a positive integer');
        }
        break;
      case '--max-horizontal-shots':
        opts.maxHorizontalShots = Number(next());
        if (!Number.isInteger(opts.maxHorizontalShots) || opts.maxHorizontalShots < 0) {
          throw new Error('--max-horizontal-shots must be a non-negative integer');
        }
        break;
      case '--out':
        opts.out = path.resolve(process.cwd(), next());
        break;
      case '--settle-ms':
        opts.settleMs = Math.max(0, Number(next()));
        break;
      case '--scroll-delay-ms':
        opts.scrollDelayMs = Math.max(0, Number(next()));
        break;
      default:
        throw new Error(`Unknown option: ${arg}`);
    }
  }
  if (opts.help || opts.listPages) return opts;
  opts.pages = opts.pages?.length ? opts.pages : [...PAGE_ORDER];
  if (opts.pages.includes('all')) opts.pages = [...PAGE_ORDER];
  opts.pages = [...new Set(opts.pages.map((p) => PAGE_ALIASES[p] ?? p))];
  for (const page of opts.pages) {
    if (!PAGE_ORDER.includes(page)) {
      throw new Error(`Unknown page "${page}". Available: ${PAGE_ORDER.join(', ')}`);
    }
  }
  const order = opts.pages.map((p) => PAGE_ORDER.indexOf(p));
  if (order.some((v, i) => i > 0 && v < order[i - 1])) {
    opts.pages.sort((a, b) => PAGE_ORDER.indexOf(a) - PAGE_ORDER.indexOf(b));
  }
  const raw = String(opts.orientation).toLowerCase().split(',').map((s) => s.trim()).filter(Boolean);
  if (raw.includes('both')) opts.orientations = ['portrait', 'landscape'];
  else {
    opts.orientations = [...new Set(raw)];
    if (!opts.orientations.length || opts.orientations.some((o) => !['portrait', 'landscape'].includes(o))) {
      throw new Error('--orientation must be portrait, landscape, or both');
    }
  }
  return opts;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function findAdb() {
  const candidates = [
    process.env.ADB,
    process.env.ANDROID_HOME && path.join(process.env.ANDROID_HOME, 'platform-tools', 'adb'),
    process.env.ANDROID_SDK_ROOT && path.join(process.env.ANDROID_SDK_ROOT, 'platform-tools', 'adb'),
    path.join(os.homedir(), 'Library/Android/sdk/platform-tools/adb'),
    'adb',
  ].filter(Boolean);
  for (const candidate of candidates) {
    if (candidate === 'adb' || fs.existsSync(candidate)) return candidate;
  }
  throw new Error('adb not found. Set ANDROID_HOME/ADB or install Android platform-tools.');
}

const ADB = findAdb();
let serial = null;
const activeForwards = new Set();
let cdp = null;
let originalRotation = null;
let startedAt = new Date().toISOString();
let screenshots = [];
let options = null;
let outDir = null;

function log(message) {
  process.stdout.write(`[fold-screens] ${message}\n`);
}

async function adbRaw(args, { timeout = 20000, allowFail = false } = {}) {
  try {
    const result = await execFileAsync(ADB, args, {
      timeout,
      maxBuffer: 16 * 1024 * 1024,
      env: { ...process.env },
    });
    return result.stdout ?? '';
  } catch (error) {
    if (allowFail) return null;
    const stderr = String(error.stderr ?? '').trim();
    throw new Error(`adb ${args.join(' ')} failed${stderr ? `: ${stderr}` : ''}`);
  }
}

const adb = (args, opts) => adbRaw(['-s', serial, ...args], opts);

async function listDevices() {
  const text = await adbRaw(['devices', '-l']);
  return text
    .split('\n')
    .slice(1)
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => {
      const parts = line.split(/\s+/);
      return { serial: parts[0], state: parts[1], detail: line };
    })
    .filter((d) => d.state === 'device');
}

async function chooseDevice(requested) {
  const devices = await listDevices();
  const rejectNetwork = (d, why) => {
    throw new Error(
      `Refusing network/IP ADB device ${d.serial} (${why}). Connect the phone by USB or use an emulator.`,
    );
  };
  if (requested && requested !== 'auto') {
    const found = devices.find((d) => d.serial === requested);
    if (!found) throw new Error(`ADB device "${requested}" is not connected.`);
    if (requested.includes(':') && !requested.startsWith('emulator-')) {
      rejectNetwork(found, 'network device, likely the TV');
    }
    return requested;
  }
  const s25 = devices.find((d) => d.serial === S25_SERIAL);
  if (s25) return s25.serial;
  const emulator =
    devices.find((d) => d.serial === 'emulator-5554') ??
    devices.find((d) => d.serial.startsWith('emulator-'));
  if (emulator) return emulator.serial;
  const other = devices.find((d) => !d.serial.includes(':'));
  if (other) return other.serial;
  throw new Error('No usable Android device connected. Plug in the S25 or start an emulator.');
}

class CdpClient {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.nextId = 0;
    this.pending = new Map();
  }

  async connect() {
    this.ws = new WebSocket(this.wsUrl);
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('CDP WebSocket connect timeout')), 8000);
      this.ws.addEventListener('open', () => {
        clearTimeout(timer);
        resolve();
      });
      this.ws.addEventListener('error', () => {
        clearTimeout(timer);
        reject(new Error('CDP WebSocket connection failed'));
      });
    });
    this.ws.addEventListener('message', (event) => {
      let msg;
      try {
        msg = JSON.parse(event.data);
      } catch {
        return;
      }
      if (!msg.id) return;
      const pending = this.pending.get(msg.id);
      if (!pending) return;
      this.pending.delete(msg.id);
      if (msg.error) pending.reject(new Error(`CDP error: ${msg.error.message}`));
      else pending.resolve(msg.result);
    });
    this.ws.addEventListener('close', () => {
      for (const pending of this.pending.values()) pending.reject(new Error('CDP connection closed'));
      this.pending.clear();
    });
  }

  send(method, params = {}) {
    return new Promise((resolve, reject) => {
      const id = ++this.nextId;
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async eval(expression) {
    const result = await this.send('Runtime.evaluate', {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (result.exceptionDetails) {
      const description =
        result.exceptionDetails.exception?.description ??
        result.exceptionDetails.text ??
        'JavaScript evaluation failed';
      throw new Error(description);
    }
    return result.result?.value;
  }

  async screenshot(file) {
    const result = await this.send('Page.captureScreenshot', {
      format: 'png',
      // fromSurface:true clips/squashes the top of the S25 WebView; the
      // compositor capture (false) matches the real device rendering.
      fromSurface: false,
      captureBeyondViewport: false,
    });
    await fsp.writeFile(file, Buffer.from(result.data, 'base64'));
  }

  close() {
    try {
      this.ws?.close();
    } catch {
      /* noop */
    }
  }
}

async function findWebViewTarget() {
  const unix = await adb(['shell', 'cat', '/proc/net/unix'], { allowFail: true });
  if (!unix) return null;
  const sockets = [...unix.matchAll(/@(webview_devtools_remote_\d+)/g)].map((m) => m[1]);
  for (const socket of [...new Set(sockets)].reverse()) {
    let port = null;
    try {
      port = (await adb(['forward', 'tcp:0', `localabstract:${socket}`])).trim();
      if (!/^\d+$/.test(port)) throw new Error('adb forward did not return a port');
      activeForwards.add(port);
      const response = await fetch(`http://127.0.0.1:${port}/json`, {
        signal: AbortSignal.timeout(1200),
      });
      const targets = await response.json();
      const page = targets.find(
        (target) => target.type === 'page' && String(target.url).includes('tauri.localhost'),
      );
      if (page?.webSocketDebuggerUrl) {
        return { port, socket, wsUrl: page.webSocketDebuggerUrl, target: page };
      }
    } catch {
      /* try the next socket */
    }
    if (port) {
      await adb(['forward', '--remove', `tcp:${port}`], { allowFail: true });
      activeForwards.delete(port);
    }
  }
  return null;
}

async function attachWebView(timeoutMs = 25000) {
  const deadline = Date.now() + timeoutMs;
  let lastError = null;
  while (Date.now() < deadline) {
    const target = await findWebViewTarget();
    if (target) {
      try {
        const client = new CdpClient(target.wsUrl);
        await client.connect();
        await client.send('Runtime.enable');
        await client.send('Page.enable');
        return client;
      } catch (error) {
        lastError = error;
      }
    }
    await sleep(350);
  }
  throw new Error(`WebView DevTools did not become available${lastError ? `: ${lastError.message}` : ''}`);
}

async function waitFor(condition, description, timeoutMs = 7000, intervalMs = 80) {
  const deadline = Date.now() + timeoutMs;
  let last;
  while (Date.now() < deadline) {
    try {
      last = await condition();
      if (last) return last;
    } catch {
      /* transient during navigation */
    }
    await sleep(intervalMs);
  }
  throw new Error(`Timed out waiting for ${description}`);
}

const pathname = () => cdp.eval('location.pathname');

async function visible(selector) {
  return cdp.eval(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!el) return false;
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    return rect.width > 0 && rect.height > 0 && style.visibility !== 'hidden' && style.display !== 'none';
  })()`);
}

async function clickSelector(selector) {
  return cdp.eval(`(() => {
    const el = [...document.querySelectorAll(${JSON.stringify(selector)})].find((candidate) => {
      const rect = candidate.getBoundingClientRect();
      const style = getComputedStyle(candidate);
      return rect.width > 0 && rect.height > 0 && style.visibility !== 'hidden' && style.display !== 'none' && !candidate.disabled;
    });
    if (!el) return false;
    el.click();
    return true;
  })()`);
}

async function clickWhenReady(selector, description, timeoutMs = 7000) {
  await waitFor(() => clickSelector(selector), description, timeoutMs);
}

async function clickButtonText(text, description = text) {
  return waitFor(
    () =>
      cdp.eval(`(() => {
        const el = [...document.querySelectorAll('button')].find((candidate) => {
          const rect = candidate.getBoundingClientRect();
          const style = getComputedStyle(candidate);
          return rect.width > 0 && rect.height > 0 && style.visibility !== 'hidden' && style.display !== 'none' && !candidate.disabled && candidate.textContent.replace(/\\s+/g, ' ').trim() === ${JSON.stringify(text)};
        });
        if (!el) return false;
        el.click();
        return true;
      })()`),
    description,
  );
}

async function waitPath(expected, description = `route ${expected}`, timeoutMs = 7000) {
  const matcher = typeof expected === 'function' ? expected : (p) => p === expected;
  return waitFor(async () => {
    const current = await pathname();
    return matcher(current) ? current : null;
  }, description, timeoutMs);
}

async function waitForDeck() {
  await waitPath('/deck', 'deck route');
  await waitFor(() => visible('main.deck-main'), 'deck content', 6000);
  await sleep(options.settleMs);
}

async function pickServer() {
  const wanted = options.server ?? DEFAULT_SERVER_BY_TARGET[serial] ?? 'macOS';
  const picked = await waitFor(
    () =>
      cdp.eval(`(() => {
        const cards = [...document.querySelectorAll('.server-card')].filter((el) => {
          const rect = el.getBoundingClientRect();
          return rect.width > 0 && rect.height > 0 && !el.disabled;
        });
        if (!cards.length) return null;
        const named = cards.map((el) => ({ el, name: el.querySelector('.server-name')?.textContent?.trim() ?? '' }));
        const wanted = ${JSON.stringify(wanted)};
        const match = named.find((entry) => entry.name === wanted) || named.find((entry) => entry.el.textContent.includes('Last used')) || named.find((entry) => /Paired/.test(entry.el.textContent));
        if (!match) return { pending: false, names: named.map((entry) => entry.name) };
        match.el.click();
        return { pending: false, clicked: match.name };
      })()`),
    'paired server in picker',
    12000,
  );
  if (!picked?.clicked) {
    throw new Error(
      `No paired server matching "${wanted}" on the picker (found: ${picked?.names?.join(', ') || 'none'}). Pair the device once, or pass --server.`,
    );
  }
  log(`server picker: selected “${picked.clicked}”`);
  const end = Date.now() + 12000;
  while (Date.now() < end) {
    const p = await pathname();
    if (p === '/deck') {
      await waitForDeck();
      return;
    }
    if (p === '/pair') throw new Error(`Server “${picked.clicked}” is not paired on this device — pair it first.`);
    if (p !== '/connecting' && p !== '/connect') await sleep(120);
    else await sleep(200);
  }
  throw new Error(`Timed out connecting to “${picked.clicked}” from the server picker.`);
}

async function resetToDeck() {
  for (let i = 0; i < 12; i++) {
    const p = await pathname();
    if (p === '/deck') {
      await waitForDeck();
      return;
    }
    if (p === '/connect') {
      await pickServer();
      return;
    }
    if (p === '/pair') {
      throw new Error('Device is on the pairing screen. Pair it first, then rerun.');
    }
    if (await clickSelector('button[aria-label="Close page"]')) {
      await sleep(220);
      continue;
    }
    // Layout manager has no page header close button; its Cancel returns to the deck.
    try {
      await clickButtonText('Cancel', 'Cancel button');
      await sleep(220);
      continue;
    } catch {
      /* no visible Cancel; fall through to history */
    }
    await cdp.eval('history.back()');
    await sleep(260);
  }
  throw new Error(`Could not return to the deck (currently at ${await pathname()}).`);
}

async function goSettings() {
  await clickWhenReady('button[aria-label="Settings"]', 'Settings button');
  await waitPath('/settings');
  await waitFor(() => visible('main.page-body'), 'Settings content');
}

async function goProfiles() {
  await goSettings();
  await clickWhenReady('a[href="/profiles"]', 'Profiles & layout button');
  await waitPath('/profiles');
  await waitFor(() => visible('.manager-page'), 'Profiles content');
}

async function goProfileEditor() {
  await goProfiles();
  await waitFor(
    () => cdp.eval(`!!document.querySelector('.profile-row.profile-active button[aria-label^="Edit "]') || !!document.querySelector('button[aria-label^="Edit "]')`),
    'profile Edit button',
  );
  await cdp.eval(`(() => {
    const el = document.querySelector('.profile-row.profile-active button[aria-label^="Edit "]') || document.querySelector('button[aria-label^="Edit "]');
    el.click();
    return true;
  })()`);
  await waitPath((p) => /^\/profiles\/[^/]+\/edit$/.test(p), 'profile editor route');
  await waitFor(() => visible('.editor-page'), 'profile editor content');
}

async function goImport() {
  await goProfiles();
  await clickWhenReady('a[href="/profiles/import"]', 'Import button');
  await waitPath('/profiles/import');
  await waitFor(() => visible('[data-testid="import-dialog"]'), 'import content');
}

async function goExport() {
  await goProfiles();
  await clickWhenReady('a[href="/profiles/export"]', 'Export button');
  await waitPath('/profiles/export');
  await waitFor(() => visible('[data-testid="export-dialog"]'), 'export content');
}

async function goDeleteConfirm() {
  await goProfiles();
  await waitFor(
    () => cdp.eval(`!!document.querySelector('.profile-row.profile-active button[aria-label^="Delete "]') || !!document.querySelector('button[aria-label^="Delete "]')`),
    'profile Delete button',
  );
  await cdp.eval(`(() => {
    const el = document.querySelector('.profile-row.profile-active button[aria-label^="Delete "]') || document.querySelector('button[aria-label^="Delete "]');
    el.click();
    return true;
  })()`);
  await waitPath((p) => /^\/profiles\/[^/]+\/delete$/.test(p), 'delete confirmation route');
  await waitFor(
    () => cdp.eval(`document.querySelector('h1')?.textContent?.trim() === 'Delete profile'`),
    'delete confirmation page',
  );
}

async function goLayoutManager() {
  await clickWhenReady('[data-testid="layout-manager-button"]', 'Layout manager button');
  await waitPath((p) => p.endsWith('/layout'), 'layout manager route');
  await waitFor(() => visible('.layout-panel'), 'layout manager content');
}

async function longPressFirstKey() {
  const target = await cdp.eval(`(() => {
    const candidates = [...document.querySelectorAll('.key-tile')].filter((el) => {
      const rect = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      return !el.classList.contains('key-empty') && !el.classList.contains('key-back') && rect.width > 0 && rect.height > 0 && style.visibility !== 'hidden' && rect.top >= 0 && rect.bottom <= innerHeight;
    });
    const el = candidates[0];
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2, dpr: devicePixelRatio, label: el.getAttribute('aria-label') ?? '' };
  })()`);
  if (!target) throw new Error('No visible occupied deck key to long-press');
  const px = Math.round(target.x * target.dpr);
  const py = Math.round(target.y * target.dpr);
  await adb(['shell', 'input', 'swipe', String(px), String(py), String(px), String(py), '1000']);
  try {
    await waitFor(() => visible('[data-testid="change-action"]'), 'Edit key content after long-press', 6000);
  } catch {
    // One retry with a slightly longer hold (device timing varies).
    await adb(['shell', 'input', 'swipe', String(px), String(py), String(px), String(py), '1300']);
    await waitFor(() => visible('[data-testid="change-action"]'), 'Edit key content after long-press retry', 7000);
  }
  await waitPath((p) => /^\/profiles\/[^/]+\/edit$/.test(p), 'key editor route');
}

async function goEditKey() {
  await longPressFirstKey();
}

async function goChooser() {
  await goEditKey();
  await clickWhenReady('[data-testid="change-action"]', 'Change action button');
  await waitFor(() => visible('[data-testid="chooser-search"]'), 'New key chooser');
  await waitFor(() => visible('.action-chooser-section'), 'chooser sections');
}

async function goPicker() {
  await clickWhenReady('button[aria-label="Disconnect from PC"]', 'Disconnect from PC button');
  await waitPath('/connect', 'server picker route');
  await waitFor(() => visible('.picker-screen'), 'server picker content');
  await waitFor(() => visible('.server-card'), 'server cards in picker', 8000);
}

const ENTER_PAGE = {
  deck: async () => {},
  settings: goSettings,
  profiles: goProfiles,
  'profile-editor': goProfileEditor,
  import: goImport,
  export: goExport,
  'delete-confirm': goDeleteConfirm,
  'layout-manager': goLayoutManager,
  'edit-key': goEditKey,
  chooser: goChooser,
  picker: goPicker,
};

async function setOrientationSetting(orientation) {
  const userRotation = orientation === 'landscape' ? '1' : '0';
  await adb(['shell', 'settings', 'put', 'system', 'accelerometer_rotation', '0']);
  await adb(['shell', 'settings', 'put', 'system', 'user_rotation', userRotation]);
  const isLandscape = () => cdp.eval('innerWidth > innerHeight');
  const expected = orientation === 'landscape';
  await waitFor(
    async () => ((await isLandscape()) === expected ? true : false),
    `${orientation} rotation`,
    8000,
    120,
  );
  await sleep(options.settleMs);
}

const ENSURE_SCROLLER = `(() => {
  const visible = (el) => {
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    return rect.width > 0 && rect.height > 0 && style.visibility !== 'hidden' && style.display !== 'none';
  };
  let best = null;
  let bestDiff = 0;
  const candidates = [...document.querySelectorAll('main, .page-body, .layout-body, .key-editor-page, .deck-main, .picker-screen, .editor-inspector, .layout-canvas-wrap, .action-chooser-section-body')];
  for (const el of candidates) {
    if (!visible(el)) continue;
    const style = getComputedStyle(el);
    if (!['auto', 'scroll'].includes(style.overflowY)) continue;
    const diff = el.scrollHeight - el.clientHeight;
    if (diff > bestDiff) { best = el; bestDiff = diff; }
  }
  window.__foldScroller = best;
  if (!best) return { scrollable: false, max: 0, scrollTop: 0, scrollHeight: 0, clientHeight: 0, desc: 'none' };
  best.scrollTop = 0;
  return { scrollable: bestDiff > 8, max: bestDiff, scrollTop: 0, scrollHeight: best.scrollHeight, clientHeight: best.clientHeight, desc: (best.tagName + '.' + String(best.className || '')).slice(0, 70) };
})()`;

const SCROLL_STEP = `(() => {
  const scroller = window.__foldScroller;
  if (!scroller) return { done: true, scrollTop: 0, max: 0 };
  const max = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
  const before = scroller.scrollTop;
  scroller.scrollTop = Math.min(max, before + Math.max(240, Math.round(scroller.clientHeight * 0.82)));
  return { done: scroller.scrollTop <= before + 2, scrollTop: scroller.scrollTop, max, scrollHeight: scroller.scrollHeight, clientHeight: scroller.clientHeight };
})()`;

// Horizontal sub-scrollers (editor grid, Layout manager canvas) are not the
// page's main vertical scroller. Prefer the deepest visible horizontal
// scroller intersecting the current viewport.
const FIND_HSCROLLER = `(() => {
  const visible = (el) => {
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    return rect.width > 0 && rect.height > 0 && style.visibility !== 'hidden' && style.display !== 'none';
  };
  let best = null;
  for (const el of document.querySelectorAll('*')) {
    if (el === document.body || el === document.documentElement) continue;
    if (el.matches('textarea, input, select, pre, code, [contenteditable="true"]')) continue;
    const style = getComputedStyle(el);
    if (!['auto', 'scroll'].includes(style.overflowX)) continue;
    if (!visible(el)) continue;
    const rect = el.getBoundingClientRect();
    if (rect.bottom <= 0 || rect.top >= innerHeight || rect.right <= 0 || rect.left >= innerWidth) continue;
    if (el.scrollWidth - el.clientWidth <= 8) continue;
    best = el;
  }
  window.__foldHScroller = best;
  if (!best) return null;
  best.scrollLeft = 0;
  return { clientWidth: best.clientWidth, scrollWidth: best.scrollWidth, max: best.scrollWidth - best.clientWidth, desc: (best.tagName + '.' + String(best.className || '')).slice(0, 70) };
})()`;

const HSCROLL_STEP = `(() => {
  const scroller = window.__foldHScroller;
  if (!scroller) return { done: true, scrollLeft: 0, max: 0 };
  const max = Math.max(0, scroller.scrollWidth - scroller.clientWidth);
  const before = scroller.scrollLeft;
  scroller.scrollLeft = Math.min(max, before + Math.max(160, Math.round(scroller.clientWidth * 0.85)));
  return { done: scroller.scrollLeft <= before + 2, scrollLeft: scroller.scrollLeft, max, scrollWidth: scroller.scrollWidth, clientWidth: scroller.clientWidth };
})()`;

async function capturePage(page, orientation, prefix) {
  await sleep(options.settleMs);
  // Let fonts and lazy images settle before the first shot.
  await cdp.eval(`(async () => {
    try { await document.fonts?.ready; } catch {}
    await Promise.all([...document.images].filter((img) => !img.complete).map((img) => new Promise((resolve) => {
      img.addEventListener('load', resolve, { once: true });
      img.addEventListener('error', resolve, { once: true });
      setTimeout(resolve, 500);
    })));
  })()`);
  await sleep(100);

  const viewport = await cdp.eval('({ width: innerWidth, height: innerHeight, dpr: devicePixelRatio, path: location.pathname })');
  const scroller = await cdp.eval(ENSURE_SCROLLER);
  let scrollState = { scrollTop: 0, scrollHeight: scroller.scrollHeight, clientHeight: scroller.clientHeight };
  let shot = 0;
  let verticalShot = 0;
  let hasMore = true;
  while (hasMore && verticalShot < (options.scroll ? options.maxScrollShots : 1)) {
    if (shot > 0) await sleep(options.scrollDelayMs);
    verticalShot += 1;
    const number = String(verticalShot).padStart(2, '0');
    const file = `${prefix}-${number}.png`;
    await cdp.screenshot(path.join(outDir, file));
    screenshots.push({
      file,
      page,
      orientation,
      axis: 'main',
      verticalShot,
      shot: shot + 1,
      viewport,
      scrollTop: scrollState.scrollTop,
      scrollHeight: scrollState.scrollHeight,
      clientHeight: scrollState.clientHeight,
      capturedAt: new Date().toISOString(),
    });
    shot += 1;
    if (options.scroll && options.maxHorizontalShots > 0) {
      const hScroller = await cdp.eval(FIND_HSCROLLER);
      if (hScroller) {
        for (let hIndex = 2; hIndex <= options.maxHorizontalShots + 1; hIndex += 1) {
          const step = await cdp.eval(HSCROLL_STEP);
          if (step.done) break;
          await sleep(options.scrollDelayMs);
          const hFile = `${prefix}-${String(verticalShot).padStart(2, '0')}h${hIndex}.png`;
          await cdp.screenshot(path.join(outDir, hFile));
          screenshots.push({
            file: hFile,
            page,
            orientation,
            axis: 'horizontal',
            verticalShot,
            horizontalIndex: hIndex,
            shot: shot + 1,
            viewport,
            scrollTop: scrollState.scrollTop,
            scrollHeight: scrollState.scrollHeight,
            clientHeight: scrollState.clientHeight,
            scrollLeft: step.scrollLeft,
            hScrollWidth: step.scrollWidth,
            hClientWidth: step.clientWidth,
            capturedAt: new Date().toISOString(),
          });
          shot += 1;
        }
        await cdp.eval('window.__foldHScroller && (window.__foldHScroller.scrollLeft = 0)');
      }
    }
    if (!scroller.scrollable || !options.scroll || verticalShot >= options.maxScrollShots) break;
    const step = await cdp.eval(SCROLL_STEP);
    if (step.done) break;
    scrollState = step;
    hasMore = true;
  }
  await cdp.eval('window.__foldScroller && (window.__foldScroller.scrollTop = 0); window.__foldHScroller && (window.__foldHScroller.scrollLeft = 0)');
  return shot;
}

async function launchApp() {
  await adb(['shell', 'am', 'force-stop', 'com.streamdeck.client']);
  await adb(['shell', 'settings', 'put', 'system', 'accelerometer_rotation', '0']);
  await adb(['shell', 'settings', 'put', 'system', 'user_rotation', '0']);
  await adb(['shell', 'monkey', '-p', 'com.streamdeck.client', '-c', 'android.intent.category.LAUNCHER', '1']);
  cdp = await attachWebView(30000);
  // CDP can attach while the first route is still resolving.
  await sleep(400);
  for (let i = 0; i < 40; i++) {
    const p = await pathname();
    if (p === '/connect') {
      await pickServer();
      return;
    }
    if (p === '/pair') throw new Error('App opened on Pair this phone. Pair the device first.');
    if (p === '/connecting') {
      await sleep(250);
      continue;
    }
    if (p === '/deck' || p === '/settings' || p === '/profiles' || p.endsWith('/edit') || p.endsWith('/layout')) {
      await resetToDeck();
      return;
    }
    await sleep(200);
  }
  throw new Error(`App did not reach a usable route (at ${await pathname()}).`);
}

async function writeManifest(error = null) {
  if (!outDir) return;
  const manifest = {
    script: 'fold-screens',
    startedAt,
    finishedAt: new Date().toISOString(),
    device: serial ? { serial } : null,
    pages: options?.pages ?? [],
    orientations: options?.orientations ?? [],
    scroll: options?.scroll ?? true,
    maxScrollShots: options?.maxScrollShots ?? 18,
    maxHorizontalShots: options?.maxHorizontalShots ?? 4,
    server: options?.server ?? (serial ? DEFAULT_SERVER_BY_TARGET[serial] ?? null : null),
    screenshotCount: screenshots.length,
    screenshots,
    error: error ? String(error.message ?? error) : null,
  };
  try {
    await fsp.mkdir(outDir, { recursive: true });
    await fsp.writeFile(path.join(outDir, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');
  } catch (writeError) {
    log(`could not write manifest: ${writeError.message}`);
  }
}

async function cleanup() {
  try {
    if (cdp) {
      try {
        await cdp.eval('window.__foldScroller && (window.__foldScroller.scrollTop = 0)');
      } catch {
        /* page may be gone */
      }
      cdp.close();
    }
  } finally {
    if (serial && originalRotation) {
      await adbRaw(
        ['-s', serial, 'shell', 'settings', 'put', 'system', 'accelerometer_rotation', originalRotation.accel],
        { allowFail: true },
      );
      await adbRaw(
        ['-s', serial, 'shell', 'settings', 'put', 'system', 'user_rotation', originalRotation.user],
        { allowFail: true },
      );
    }
    for (const port of activeForwards) {
      await adbRaw(['forward', '--remove', `tcp:${port}`], { allowFail: true });
    }
    activeForwards.clear();
  }
}

async function main() {
  options = parseArgs(process.argv.slice(2));
  if (options.help) {
    process.stdout.write(HELP.trimStart());
    return;
  }
  if (options.listPages) {
    process.stdout.write(PAGE_ORDER.join('\n') + '\n');
    return;
  }
  if (!options.pages.length) throw new Error('No pages selected.');
  startedAt = new Date().toISOString();
  screenshots = [];

  // Validate and clear the output folder before touching the device.
  outDir = path.resolve(options.out);
  const forbidden = new Set([path.parse(outDir).root, os.homedir(), REPO_ROOT]);
  if (forbidden.has(outDir)) {
    throw new Error(`Refusing to clear ${outDir}. Choose a dedicated output folder.`);
  }
  await fsp.rm(outDir, { recursive: true, force: true });
  await fsp.mkdir(outDir, { recursive: true });
  await fsp.writeFile(path.join(outDir, 'manifest.json'), JSON.stringify({ status: 'running', startedAt }, null, 2));
  log(`output: ${path.relative(process.cwd(), outDir) || outDir} (old screens removed)`);

  serial = await chooseDevice(options.device);
  options.server ??= DEFAULT_SERVER_BY_TARGET[serial] ?? 'macOS';
  log(`device: ${serial} · server: ${options.server}`);
  originalRotation = {
    accel: (await adb(['shell', 'settings', 'get', 'system', 'accelerometer_rotation'])).trim(),
    user: (await adb(['shell', 'settings', 'get', 'system', 'user_rotation'])).trim(),
  };

  try {
    log('launching app and attaching WebView…');
    await launchApp();
    log('connected.');

    let pageIndex = 0;
    for (const orientation of options.orientations) {
      await resetToDeck();
      await setOrientationSetting(orientation);
      log(`— ${orientation} —`);
      for (const page of options.pages) {
        const number = String(PAGE_ORDER.indexOf(page) + 1).padStart(2, '0');
        const prefix = `${number}-${page}-${orientation}`;
        await resetToDeck();
        await ENTER_PAGE[page]();
        const shots = await capturePage(page, orientation, prefix);
        log(`${page}: ${shots} screen${shots === 1 ? '' : 's'}`);
        await resetToDeck();
        pageIndex += 1;
      }
    }
    await resetToDeck();
    await writeManifest();
    log(`done: ${screenshots.length} screenshots · ${path.relative(process.cwd(), outDir)}`);
  } finally {
    await cleanup();
  }
}

main().catch(async (error) => {
  console.error(`[fold-screens] ERROR: ${error.message ?? error}`);
  if (outDir && fs.existsSync(outDir)) {
    try {
      await writeManifest(error);
    } catch {
      /* ignore manifest failure */
    }
  }
  await cleanup();
  process.exitCode = 1;
});
