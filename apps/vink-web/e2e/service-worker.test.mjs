// Unit contract of the Product Service Worker (#940) in a fake worker global.
// The browser lane delivers a real push through CDP; a real notification click needs a device.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

const source = readFileSync(new URL('../service-worker/vink-service-worker.js', import.meta.url), 'utf8');
const ORIGIN = 'https://vink.test';

function load({ windows = [] } = {}) {
  const listeners = new Map();
  const shown = [];
  const opened = [];
  const focused = [];
  const self = {
    addEventListener: (type, listener) => listeners.set(type, [...(listeners.get(type) ?? []), listener]),
    skipWaiting: () => Promise.resolve(),
    location: { origin: ORIGIN },
    registration: { showNotification: async (title, options) => { shown.push({ title, options }); } },
    clients: {
      matchAll: async options => { assert.deepEqual({ ...options }, { type: 'window', includeUncontrolled: true }); return windows.map(url => ({
        url, focus: async () => { focused.push(url); return 'focused'; } })); },
      openWindow: async url => { opened.push(url); return 'opened'; },
    },
  };
  vm.runInNewContext(source, { self, URL, console });
  const dispatch = async (type, event) => {
    const pending = [];
    for (const listener of listeners.get(type) ?? []) listener({ ...event, waitUntil: promise => pending.push(promise) });
    assert.equal(pending.length, 1, `${type} extends its lifetime with waitUntil`);
    return Promise.all(pending);
  };
  return { listeners, shown, opened, focused, dispatch };
}

const data = value => ({ json: () => (typeof value === 'string' ? JSON.parse(value) : value) });

test('registers no fetch listener or cache work', () => {
  const { listeners } = load();
  assert.deepEqual([...listeners.keys()].sort(), ['install', 'notificationclick', 'push']);
  assert.doesNotMatch(source, /caches\.|fetch\(|importScripts|indexedDB|localStorage/);
});

test('every payload shows the same neutral notification without a fetch', async () => {
  for (const [payload, version] of [[undefined, 0], [data({ v: 1 }), 1], [data({ v: 2 }), 0], [data('not json'), 0],
    [data(null), 0], [data({ v: 1, title: 'Tên tác giả', url: 'https://evil.invalid/' }), 1]]) {
    const { shown, dispatch } = load();
    await dispatch('push', { data: payload });
    assert.equal(shown.length, 1);
    assert.equal(shown[0].title, 'Vink');
    assert.deepEqual({ ...shown[0].options, data: { ...shown[0].options.data } },
      { body: 'Bạn có thông báo mới', tag: 'vink-inbox', renotify: true, lang: 'vi', data: { v: version } });
  }
});

test('a click opens the fixed inbox when no inbox tab exists', async () => {
  let closed = 0;
  const { opened, focused, dispatch } = load({ windows: [`${ORIGIN}/desk/abc`, 'https://other.test/notifications'] });
  await dispatch('notificationclick', { notification: { close: () => closed++, data: { url: 'https://evil.invalid/' } } });
  assert.equal(closed, 1);
  assert.deepEqual(opened, [`${ORIGIN}/notifications`]);
  assert.deepEqual(focused, [], 'another Vink tab keeps its page and unsaved text');
});

test('a click focuses an inbox tab on the same origin', async () => {
  const { opened, focused, dispatch } = load({ windows: [`${ORIGIN}/`, `${ORIGIN}/notifications?x=1`] });
  await dispatch('notificationclick', { notification: { close() {} } });
  assert.deepEqual(focused, [`${ORIGIN}/notifications?x=1`]);
  assert.deepEqual(opened, []);
});
