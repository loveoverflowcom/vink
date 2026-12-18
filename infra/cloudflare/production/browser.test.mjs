import assert from 'node:assert/strict';
import test from 'node:test';

import { productionEdge } from './browser.mjs';

test('live guest smoke blocks writes and other origins before the first navigation', async () => {
  const requests = [];
  const apex = 'https://vink.forum';
  const page = {
    cdp: { listeners: [] },
    sessionId: 'guest',
    async send(method, params) {
      requests.push([method, params]);
    },
    async goto() {
      const [onRequest] = this.cdp.listeners;
      for (const [requestId, method, url] of [
        ['asset', 'GET', apex + '/style.css'],
        ['api', 'HEAD', apex + '/api/v1/works'],
        ['view', 'POST', apex + '/api/v1/works/work/views'],
        ['other', 'GET', 'https://other.example/'],
      ]) {
        onRequest({ sessionId: 'guest', method: 'Fetch.requestPaused', params: { requestId, request: {method, url} } });
      }
      throw new Error('navigation fixture stops here');
    },
  };
  await assert.rejects(productionEdge(page, {
    args: { base: apex, revision: 'a'.repeat(40), 'empty-catalog': 'true' }, check: assert.ok,
  }), /navigation fixture stops here/);
  assert.deepEqual(requests, [
    ['Network.setBypassServiceWorker', { bypass: true }],
    ['Network.setBlockedURLs', { urls: ['ws://*', 'wss://*'] }],
    ['Fetch.enable', { patterns: [{urlPattern: '*'}] }],
    ['Fetch.continueRequest', { requestId: 'asset' }],
    ['Fetch.continueRequest', { requestId: 'api' }],
    ['Fetch.failRequest', { requestId: 'view', errorReason: 'BlockedByClient' }],
    ['Fetch.failRequest', { requestId: 'other', errorReason: 'BlockedByClient' }],
  ]);
});

test('guest journey visits the sitemap Reader directly and keeps empty catalog separate', async () => {
  const base = 'http://127.0.0.1:3000';
  const revision = 'a'.repeat(40);
  const reader = '33333333-3333-4333-8333-333333333333';
  const url = base + '/w/' + reader + '/dem-o-hue';
  for (const empty of [false, true]) {
    const visits = [];
    const checks = [];
    const page = {
      async goto(target) { visits.push(target); },
      async reload() { visits.push('reload'); },
      async waitFor() {},
      async eval(expression) {
        if (expression.includes('/sitemap-works.xml')) return [url];
        if (expression.startsWith("performance.getEntriesByType('resource')")) {
          return ['vink_bg.wasm', 'vink.css'].map(name => '/_v/' + revision + '/pkg/' + name);
        }
        checks.push(expression);
        return true;
      },
    };
    const args = { base, revision, ...(empty ? { 'empty-catalog': 'true' } : { reader }) };
    await productionEdge(page, { args, check: assert.ok });
    assert.deepEqual(visits, [base + '/', ...empty ? [] : [url, 'reload'], base + '/desk', base + '/me']);
    for (const marker of ['redirectCount', 'og:url', '/works/' + reader + '/reader', '#reader-paper']) {
      assert.equal(checks.some(expression => expression.includes(marker)), !empty, marker);
    }
  }
});
