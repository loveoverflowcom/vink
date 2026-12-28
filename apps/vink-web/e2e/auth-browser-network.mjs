const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function hasPrivateNoStore(cacheControl) {
  // The production Worker normalizes private API responses to no-store at the edge.
  return cacheControl === 'private, no-store' || cacheControl === 'no-store';
}

export function captureRequest(page, method, path) {
  let requests = 0;
  const listener = (event) => {
    if (event.sessionId !== page.sessionId || event.method !== 'Network.requestWillBeSent') return;
    const { request } = event.params;
    if (request.method === method && new URL(request.url).pathname === path) requests++;
  };
  page.cdp.listeners.push(listener);
  return {
    count: () => requests,
    close: () => { page.cdp.listeners = page.cdp.listeners.filter((item) => item !== listener); },
  };
}

/**
 * Hold the first matching real answer before delivery. Can release it or lose the ACK.
 * `nextDocument` lets the current document's own reads pass. Arm with it before a load or a reload:
 * once its document is replaced, Chrome never reports how a held read ended.
 */
export async function holdAnswer(page, method, path, matchesUrl = () => true, { nextDocument = false } = {}) {
  let held;
  let networkDone;
  const current = nextDocument ? (await page.send('Page.getFrameTree')).frameTree.frame.loaderId : null;
  const loaders = new Map();
  const fromCurrent = async (networkId) => {
    for (let i = 0; !loaders.has(networkId) && i < 40; i++) await sleep(5);
    return loaders.get(networkId) === current;
  };
  const listener = async (event) => {
    if (event.sessionId !== page.sessionId) return;
    if (nextDocument && event.method === 'Network.requestWillBeSent') {
      loaders.set(event.params.requestId, event.params.loaderId);
    }
    if (held && event.params?.requestId === held.networkId &&
        (event.method === 'Network.loadingFinished' || event.method === 'Network.loadingFailed')) {
      networkDone = event.method;
    }
    if (event.method !== 'Fetch.requestPaused') return;
    const { request, requestId, networkId, responseStatusCode, responseHeaders } = event.params;
    const url = new URL(request.url);
    const matches = request.method === method && url.pathname === path && matchesUrl(url);
    if (!held && matches && !(nextDocument && await fromCurrent(networkId)) && !held) {
      held = { requestId, networkId, status: responseStatusCode, responseHeaders };
    } else {
      page.send('Fetch.continueRequest', { requestId }).catch(() => {});
    }
  };
  page.cdp.listeners.push(listener);
  await page.send('Fetch.enable', { patterns: [{ urlPattern: `*${path}*`, requestStage: 'Response' }] });
  const waitForDisposition = async () => {
    for (let i = 0; !networkDone && i < 100; i++) await sleep(50);
    // Chrome reports nothing when the held document was replaced or its script never read the body.
    if (!networkDone) throw new Error(`no network disposition for ${method} ${path} (document replaced or body unread?)`);
    return networkDone;
  };
  const dispose = async () => {
    page.cdp.listeners = page.cdp.listeners.filter((item) => item !== listener);
    await page.send('Fetch.disable');
  };
  return {
    async held() {
      for (let i = 0; !held && i < 160; i++) await sleep(50);
      if (!held) throw new Error(`timed out holding ${method} ${path}`);
      return held.status;
    },
    responseHeader(name) {
      return held?.responseHeaders?.find((header) => header.name.toLowerCase() === name)?.value;
    },
    async finish(drop = false, waitForDelivery = false) {
      try {
        if (drop) await page.send('Fetch.failRequest', { requestId: held.requestId, errorReason: 'ConnectionClosed' });
        else if (networkDone !== 'Network.loadingFailed') {
          // The page can abort the held read just before this call: Chrome drops the interception,
          // then reports `loadingFailed`. Only that report explains a refused release.
          await page.send('Fetch.continueRequest', { requestId: held.requestId }).catch(async (error) => {
            if (await waitForDisposition() !== 'Network.loadingFailed') throw error;
          });
        }
        if (waitForDelivery) {
          await waitForDisposition();
          await page.eval('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))');
        }
        return networkDone;
      } finally {
        await dispose();
      }
    },
    // The app should abort a pending read on teardown. Releasing its response first can
    // race Chrome removing the interception and does not demonstrate the abort.
    async cancelled() {
      try {
        return await waitForDisposition() === 'Network.loadingFailed';
      } finally {
        await dispose();
      }
    },
  };
}
