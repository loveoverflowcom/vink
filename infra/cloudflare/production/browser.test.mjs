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
