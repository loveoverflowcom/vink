import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const bootstrap = readFileSync(new URL('../appearance.js', import.meta.url), 'utf8');

test('appearance bootstrap follows the OS without touching storage', () => {
  const root = {dataset: {}};
  const links = new Map([
    ['vink-favicon', '/pkg/brand/quote-mark-light.svg'],
    ['vink-manifest', '/pkg/brand/quote-manifest-light.webmanifest'],
    ['vink-bar-light', '#efe8f6'],
    ['vink-bar-dark', '#17121d'],
  ]);
  let osChanged, themeChanged;
  const media = {matches: false, addEventListener(_, listener) { osChanged = listener; }};
  const sandbox = {
    document: {
      documentElement: root,
      getElementById(id) {
        return {
          getAttribute() { return links.get(id); },
          setAttribute(_, value) { links.set(id, value); },
        };
      },
    },
    get localStorage() { assert.fail('head bootstrap must never access storage'); },
    matchMedia() { return media; },
    MutationObserver: class {
      constructor(listener) { themeChanged = listener; }
      observe(target, {attributeFilter}) {
        assert.equal(target, root);
        assert.equal(attributeFilter.join(','), 'data-theme');
      }
    },
  };
  runInNewContext(bootstrap, sandbox);
  const expectLinks = (theme, browser = theme) => {
    assert.equal(links.get('vink-favicon'), `/pkg/brand/quote-mark-${browser}.svg`);
    assert.equal(links.get('vink-manifest'), `/pkg/brand/quote-manifest-${theme}.webmanifest`);
    // Both tags carry the shown theme, so the one matching the OS never keeps the other colour.
    for (const bar of ['light', 'dark']) {
      assert.equal(links.get('vink-bar-' + bar), {light: '#efe8f6', dark: '#17121d'}[theme]);
    }
  };
  expectLinks('light');
  media.matches = true;
  osChanged();
  expectLinks('dark');
  assert.deepEqual(root.dataset, {});

  // The tab strip belongs to the browser: the in-app theme leaves the favicon alone.
  root.dataset.theme = 'light';
  themeChanged();
  expectLinks('light', 'dark');
  delete root.dataset.theme;
  themeChanged();
  expectLinks('dark');
});

function createBootstrapSandbox(extra = {}) {
  const root = {dataset: {}};
  const links = new Map([
    ['vink-favicon', '/pkg/brand/quote-mark-light.svg'],
    ['vink-manifest', '/pkg/brand/quote-manifest-light.webmanifest'],
    ['vink-bar-light', '#efe8f6'],
    ['vink-bar-dark', '#17121d'],
  ]);
  const media = {matches: false, addEventListener() {}};
  const win = {};
  const sandbox = {
    window: win,
    document: {
      documentElement: root,
      querySelector(selector) {
        assert.equal(selector, "meta[name='vink-api-codec']");
        return extra.authCodec ? {getAttribute: () => extra.authCodec} : null;
      },
      getElementById(id) {
        return {
          getAttribute() { return links.get(id); },
          setAttribute(_, value) { links.set(id, value); },
        };
      },
    },
    get localStorage() { assert.fail('head bootstrap must never access storage'); },
    matchMedia() { return media; },
    MutationObserver: class { observe() {} },
    setTimeout() { return 1; },
    clearTimeout() {},
    ...extra,
  };
  return {sandbox, win, root};
}

test('appearance bootstrap starts a single-use no-store session preflight without touching storage', async () => {
  const calls = [];
  let closed = false;
  const fakeResponse = {status: 200};
  const {sandbox, win, root} = createBootstrapSandbox({
    fetch(url, init) {
      calls.push({url, init});
      return Promise.resolve(fakeResponse);
    },
    AbortController: class {
      constructor() { this.signal = {aborted: false}; }
      abort() { this.signal.aborted = true; }
    },
    BroadcastChannel: class {
      constructor(name) { assert.equal(name, 'vink-session'); }
      close() { closed = true; }
    },
  });
  runInNewContext(bootstrap, sandbox);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, '/api/v1/auth/session');
  assert.equal(calls[0].init.credentials, 'same-origin');
  assert.equal(calls[0].init.cache, 'no-store');
  assert.equal(calls[0].init.headers.accept, 'application/json');
  assert.deepEqual(root.dataset, {});
  assert.equal(typeof win.__vinkSessionPreflight, 'function');

  const first = win.__vinkSessionPreflight(true);
  assert.equal(await first, fakeResponse);
  assert.equal(closed, true);
  assert.equal(win.__vinkSessionPreflight, undefined);
});

test('cross-tab session broadcast cancels and deletes an unconsumed preflight', () => {
  let aborted = false;
  let closed = false;
  let channelInstance = null;
  const {sandbox, win} = createBootstrapSandbox({
    fetch() { return new Promise(() => {}); },
    AbortController: class {
      constructor() { this.signal = {}; }
      abort() { aborted = true; }
    },
    BroadcastChannel: class {
      constructor(name) { assert.equal(name, 'vink-session'); channelInstance = this; }
      close() { closed = true; }
    },
  });
  runInNewContext(bootstrap, sandbox);
  assert.equal(typeof win.__vinkSessionPreflight, 'function');
  channelInstance.onmessage({data: 'changed'});
  assert.equal(aborted, true);
  assert.equal(closed, true);
  assert.equal(win.__vinkSessionPreflight, undefined);
});

test('discarding an unconsumed preflight aborts the request and clears the slot', () => {
  let aborted = false;
  let closed = false;
  const {sandbox, win} = createBootstrapSandbox({
    fetch() { return new Promise(() => {}); },
    AbortController: class {
      constructor() { this.signal = {}; }
      abort() { aborted = true; }
    },
    BroadcastChannel: class {
      close() { closed = true; }
    },
  });
  runInNewContext(bootstrap, sandbox);
  assert.equal(win.__vinkSessionPreflight(false), null);
  assert.equal(aborted, true);
  assert.equal(closed, true);
  assert.equal(win.__vinkSessionPreflight, undefined);
});

test('session preflight uses the same explicit Protobuf opt-in as Product Auth', async () => {
  const calls = [];
  const {sandbox, win} = createBootstrapSandbox({
    authCodec: ' Protobuf ',
    fetch(url, init) { calls.push(init.headers.accept); return Promise.resolve({status: 200}); },
  });
  runInNewContext(bootstrap, sandbox);
  assert.deepEqual(calls, ['application/protobuf, application/json;q=0.5']);
  await win.__vinkSessionPreflight(true);
});
