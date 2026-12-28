import { setTimeout as sleep } from 'node:timers/promises';

/** Counts and optionally drops/holds real traffic of one page. */
export class Wire {
  constructor(page) {
    this.page = page;
    this.requests = [];
    this.responses = [];
    this.drop = null; // { method, suffix }: fail the next matching response after the server answered
    this.hold = null; // { method, suffix }: hold the next matching request before it reaches the server
    this.holdResponse = null; // { method, suffix }: hold the next matching response after the server answered
    this.failBefore = null; // { method, suffix }: fail the next matching request before it reaches the server
    this.held = null;
    this.heldResponse = null;
    this.dropped = 0;
    this.listener = (message) => {
      if (message.sessionId !== page.sessionId) return;
      if (message.method === 'Network.requestWillBeSent') {
        const { request } = message.params;
        const path = new URL(request.url).pathname;
        if (path.startsWith('/api/v1/')) {
          const contentType = Object.entries(request.headers).find(([name]) => name.toLowerCase() === 'content-type')?.[1];
          this.requests.push({ method: request.method, path, contentType });
        }
      }
      if (message.method === 'Network.responseReceived') {
        const { response } = message.params;
        const path = new URL(response.url).pathname;
        if (path.startsWith('/api/v1/staff/')) {
          const header = (key) => Object.entries(response.headers).find(([name]) => name.toLowerCase() === key)?.[1];
          this.responses.push({ path, status: response.status, contentType: header('content-type'), cache: header('cache-control') });
        }
      }
      if (message.method === 'Fetch.requestPaused') this.paused(message.params).catch(() => {});
    };
    page.cdp.listeners.push(this.listener);
  }

  async paused({ requestId, request, responseStatusCode }) {
    const path = new URL(request.url).pathname;
    const matches = (rule) => rule && request.method === rule.method && path.endsWith(rule.suffix);
    if (responseStatusCode !== undefined) {
      if (matches(this.drop)) {
        this.drop = null;
        this.dropped += 1;
        await this.page.send('Fetch.failRequest', { requestId, errorReason: 'ConnectionClosed' });
      } else if (matches(this.holdResponse) && !this.heldResponse) {
        this.heldResponse = requestId;
      } else await this.page.send('Fetch.continueRequest', { requestId });
    } else if (matches(this.failBefore)) {
      this.failBefore = null;
      await this.page.send('Fetch.failRequest', { requestId, errorReason: 'ConnectionRefused' });
    } else if (matches(this.hold) && !this.held) {
      this.held = requestId;
    } else await this.page.send('Fetch.continueRequest', { requestId });
  }

  enable(urlPatterns = ['*/api/v1/works/*', '*/api/v1/drafts/*']) {
    const patterns = [];
    for (const urlPattern of urlPatterns) {
      patterns.push({ urlPattern, requestStage: 'Request' }, { urlPattern, requestStage: 'Response' });
    }
    return this.page.send('Fetch.enable', { patterns });
  }

  async close() {
    this.page.cdp.listeners = this.page.cdp.listeners.filter((l) => l !== this.listener);
    await this.page.send('Fetch.disable').catch(() => {});
  }

  count(method, suffix) {
    return this.requests.filter((r) => r.method === method && r.path.endsWith(suffix)).length;
  }

  async heldRequest() {
    const deadline = Date.now() + 10000;
    while (!this.held) {
      if (Date.now() > deadline) throw new Error('timed out waiting for the held request');
      await sleep(50);
    }
    return this.held;
  }

  async release() {
    const id = this.held;
    this.held = null;
    this.hold = null;
    await this.page.send('Fetch.continueRequest', { requestId: id });
  }

  async heldAnswer() {
    const deadline = Date.now() + 10000;
    while (!this.heldResponse) {
      if (Date.now() > deadline) throw new Error('timed out waiting for the held response');
      await sleep(50);
    }
    return this.heldResponse;
  }

  async releaseAnswer() {
    const id = this.heldResponse;
    this.heldResponse = null;
    this.holdResponse = null;
    await this.page.send('Fetch.continueRequest', { requestId: id });
  }
}
