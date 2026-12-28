// Web Push device switch (#940) on the real hydrated route, Rust state owner and Service Worker.
// Simulated: the Gateway push responses (Protobuf, in this fixture) and PushManager subscription
// objects, because headless Chrome has no push service. Real: SW registration at the fixed URL and
// scope, browser permission (set through CDP), user activation at the prompt and push dispatch to
// the worker through CDP. Provider delivery, the OS banner and a real notification click are left
// to devices (#941); the click handler has its unit contract in service-worker.test.mjs.
import assert from 'node:assert/strict';
import { isProtobuf, requestBody } from './protobuf-request.mjs';

const PUSH = '/api/v1/me/notifications/push';
const SWITCH = '#device-push-switch';
const STATUS = '#device-push-status';
const KEY = [4, ...Array(64).fill(7)];
const COPY = {
  off: 'Báo trên thiết bị này, cả khi đã đóng Vink.',
  on: 'Trên thiết bị này. Màn khóa chỉ hiện “Bạn có thông báo mới”.',
  denied: 'Trình duyệt đang chặn thông báo của Vink.',
  subscribe: 'Trình duyệt chưa tạo được đăng ký thông báo.',
  unavailable: 'Vink tạm chưa nhận đăng ký thông báo.',
  unsupported: 'Trình duyệt này chưa hỗ trợ thông báo đẩy.',
  homeScreen: 'Trên iPhone và iPad, mở Vink từ Màn hình chính để bật thông báo.',
};

const varint = value => {
  const out = [];
  let rest = BigInt(value);
  do {
    let byte = Number(rest & 0x7fn);
    rest >>= 7n;
    if (rest) byte |= 0x80;
    out.push(byte);
  } while (rest);
  return Buffer.from(out);
};
const int = (no, value) => (value ? Buffer.concat([varint(no << 3), varint(value)]) : Buffer.alloc(0));
const len = (no, value) => {
  if (value === undefined || value === null) return Buffer.alloc(0);
  const payload = Buffer.isBuffer(value) ? value : Buffer.from(value);
  return Buffer.concat([varint((no << 3) | 2), varint(payload.length), payload]);
};
const binding = b => Buffer.concat([len(1, b.generation), int(2, b.active ? 1 : 2)]);
const failure = code => len(1, Buffer.concat([len(1, code), len(2, 'Yêu cầu Web Push bị từ chối.')]));
const COMMAND = { 1: ['contract_version', 'int'], 2: ['command_key', 'string'], 3: ['installation_scope', 'string'],
  4: ['expected_binding_generation', 'string'] };
const SUBSCRIPTION = { 1: ['endpoint', 'string'], 2: ['p256dh', raw => raw.length], 3: ['auth', raw => raw.length],
  5: ['vapid_key_version', 'string'], 6: ['service_worker_scope', 'string'] };
const SCHEMAS = {
  config: { 1: ['contract_version', 'int'] },
  register: { 1: ['command', COMMAND], 2: ['subscription', SUBSCRIPTION] },
  update: { 1: ['command', COMMAND], 2: ['subscription', SUBSCRIPTION] },
  revoke: { 1: ['command', COMMAND] },
};

/** Gateway double for the four push routes. One installation, one active owner at a time. */
export function pushFixture() {
  const state = { capability: 'available', bindings: {}, fail: {}, calls: [], generation: 0 };
  const config = session => Buffer.concat([int(1, 1), int(2, state.capability === 'available' ? 2 : 1), len(3, 'local'),
    state.capability === 'available' ? len(4, Buffer.concat([len(1, 'k1'), len(2, Buffer.from(KEY))])) : Buffer.alloc(0),
    len(5, '/vink-service-worker.js'), len(6, '/'), len(7, `installation-${session}`),
    state.bindings[session] ? len(8, binding(state.bindings[session])) : Buffer.alloc(0)]);
  /** Returns [status, bytes], or null to fail the request at the network layer. */
  function answer(path, request, session, origin) {
    const op = path.slice(PUSH.length + 1);
    const body = requestBody(request, SCHEMAS[op] ?? {});
    state.calls.push({ op, method: request.method, session, body, protobuf: isProtobuf(request), origin });
    const planned = state.fail[op];
    if (planned) {
      delete state.fail[op];
      return planned === 'network' ? null : [planned[0], failure(planned[1])];
    }
    if (!session) return [401, failure('unauthenticated')];
    if (op === 'config') return [200, config(session)];
    const command = body.command ?? {};
    if (command.contract_version !== 1 || command.installation_scope !== `installation-${session}`) {
      return [422, failure('push_scope_mismatch')];
    }
    const current = state.bindings[session];
    if (op === 'revoke') {
      if (!current?.active || current.generation !== command.expected_binding_generation) {
        return [404, failure('push_binding_not_found')];
      }
      current.active = false;
      return [200, binding(current)];
    }
    if (op === 'register' ? current?.active || command.expected_binding_generation
      : !current?.active || current.generation !== command.expected_binding_generation) {
      return [409, failure('push_binding_changed')];
    }
    const sub = body.subscription;
    if (sub?.p256dh !== 65 || sub?.auth !== 16 || sub?.vapid_key_version !== 'k1' || sub?.service_worker_scope !== '/') {
      return [422, failure('push_unsupported_version')];
    }
    // A retry with the same command key answers the committed receipt.
    if (current?.commandKey === command.command_key) return [200, binding(current)];
    for (const other of Object.values(state.bindings)) other.active = false;
    state.bindings[session] = { generation: `g${++state.generation}`, active: true, commandKey: command.command_key };
    return [200, binding(state.bindings[session])];
  }
  return { state, answer, path: PUSH };
}

// Page-side PushManager double. The subscription survives reloads through a CDP binding, as
// the browser's would; nothing is written to page storage.
function fakeSource(subscription, mode) {
  return `(() => {
    if (!self.document) return;
    if (${JSON.stringify(mode)} !== 'push') { delete self.PushManager; return; }
    let current = ${JSON.stringify(subscription)};
    const fixture = self.__vinkPushFixtureState = { failSubscribe: false, subscribes: 0, unsubscribes: 0, prompts: [] };
    const report = () => self.__vinkPushReport?.(JSON.stringify(current));
    const request = Notification.requestPermission.bind(Notification);
    Notification.requestPermission = (...args) => {
      fixture.prompts.push(navigator.userActivation.isActive);
      if (fixture.dismiss) return new Promise(resolve => { fixture.dismissPrompt = () => resolve('default'); });
      return request(...args);
    };
    const make = data => {
      const sub = Object.create(PushSubscription.prototype);
      const options = Object.create(PushSubscriptionOptions.prototype);
      Object.defineProperty(options, 'applicationServerKey', { value: new Uint8Array(data.key).buffer });
      Object.defineProperties(sub, {
        endpoint: { value: data.endpoint }, expirationTime: { value: null }, options: { value: options },
        getKey: { value: name => new Uint8Array(name === 'p256dh' ? 65 : 16).fill(4).buffer },
        unsubscribe: { value: async () => {
          fixture.unsubscribes++;
          if (current?.endpoint === data.endpoint) { current = null; report(); }
          return true;
        } },
      });
      return sub;
    };
    PushManager.prototype.getSubscription = async function () { return current && make(current); };
    PushManager.prototype.subscribe = async function (options) {
      fixture.subscribes++;
      if (fixture.failSubscribe) throw new DOMException('fixture push service', 'AbortError');
      if (options?.userVisibleOnly !== true || Notification.permission !== 'granted') {
        throw new DOMException('fixture permission', 'NotAllowedError');
      }
      current = { endpoint: 'https://push.invalid/fixture/' + crypto.randomUUID(),
        key: [...new Uint8Array(options.applicationServerKey)] };
      report();
      return make(current);
    };
  })()`;
}

async function browserDouble(page) {
  const double = { subscription: null, mode: 'push', script: null, pending: Promise.resolve() };
  await page.send('Runtime.addBinding', { name: '__vinkPushReport' });
  const install = async () => {
    if (double.script) await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier: double.script });
    double.script = (await page.send('Page.addScriptToEvaluateOnNewDocument',
      { source: fakeSource(double.subscription, double.mode) })).identifier;
  };
  page.cdp.listeners.push(event => {
    if (event.sessionId !== page.sessionId || event.method !== 'Runtime.bindingCalled'
      || event.params.name !== '__vinkPushReport') return;
    double.subscription = JSON.parse(event.params.payload);
    double.pending = install().catch(() => {});
  });
  await install();
  return { double, install };
}

export async function webPush(page, { args, check, controlled, push }) {
  const origin = new URL(args.base).origin;
  const permission = setting => page.cdp.send('Browser.setPermission', { permission: { name: 'notifications' }, setting, origin });
  const { double, install } = await browserDouble(page);
  const calls = op => push.state.calls.filter(call => !op || call.op === op);
  const status = () => page.eval(`document.querySelector('${STATUS}')?.textContent ?? ''`);
  const switchState = () => page.eval(`(() => { const input = document.querySelector('${SWITCH}');
    return input && { checked: input.checked, disabled: input.disabled, role: input.getAttribute('role') }; })()`);
  const settled = (text, what) => page.waitFor(`(() => {
    const status = document.querySelector('${STATUS}');
    return status?.getAttribute('aria-busy') === 'false' && status.textContent.includes(${JSON.stringify(text)});
  })()`, what, 15000).catch(async error => {
    const seen = await page.eval(`JSON.stringify({ status: document.querySelector('${STATUS}')?.textContent,
      fixture: window.__vinkPushFixtureState, path: location.pathname })`).catch(() => 'unreadable');
    throw new Error(`${error.message}; page ${seen}; calls ${JSON.stringify(push.state.calls.map(c => [c.op, c.session]))}`);
  });
  // #1152: the one device switch lives in Tài khoản → Cài đặt → Thông báo.
  const open = async () => {
    await double.pending;
    await page.goto(`${args.base}/settings`);
    await page.waitFor(`(() => { const status = document.querySelector('${STATUS}');
      return document.querySelector('${SWITCH}') && status?.getAttribute('aria-busy') === 'false'
        && !status.textContent.includes('Đang kiểm tra'); })()`, 'device switch settles in Settings');
  };
  // The label is the one target of the switch; a trusted click carries user activation.
  const toggle = () => page.click('.vk-notif-device label');
  // The page reports its subscription through a CDP binding; give the event time to arrive.
  const until = async predicate => {
    const end = Date.now() + 5_000;
    while (!predicate() && Date.now() < end) await new Promise(resolve => setTimeout(resolve, 25));
    return predicate();
  };

  await permission('prompt');
  push.state.calls.length = 0;
  // The inbox keeps its list first: no device block, switch or push request there.
  await double.pending;
  await page.goto(`${args.base}/notifications`);
  await page.waitFor(`document.documentElement.dataset.hydrated === 'true' && document.querySelector('#notification-page-title') && !document.querySelector('main .vk-notif-loading')`,
    '#1152 inbox renders without the device block');
  check(await page.eval(`!document.querySelector('.vk-notif-device, ${SWITCH}, #notification-settings')
    && window.__vinkPushFixtureState.prompts.length === 0`) && calls().length === 0,
    '#1152 AC-03 /notifications has no push block, prompt or push request');
  await open();
  await settled(COPY.off, 'switch starts off');
  check(await page.eval(`document.querySelectorAll('${SWITCH}').length === 1
    && document.querySelector('#notification-settings').getAttribute('aria-labelledby') === 'notification-settings-title'
    && document.querySelector('#notification-settings-title').textContent.trim() === 'Thông báo'
    && document.querySelector('#notification-settings').closest('.vk-account-settings')
    && document.querySelector('${SWITCH}').closest('#notification-settings')`),
    '#1152 AC-03 Settings has exactly one device switch under Thông báo');
  check(calls().length === 0, 'AC-04 Settings sends no push request before the member opts in');
  check(await page.eval(`navigator.serviceWorker.getRegistration('/').then(r => !r)`),
    'AC-04 no worker is registered before opt-in');
  check((await switchState()).role === 'switch' && !(await switchState()).checked, 'switch exposes role=switch, off');

  const fixture = 'window.__vinkPushFixtureState';
  check(await page.eval(`${fixture}.prompts.length === 0`), 'opening settings never prompts');
  await page.eval(`document.querySelector('${SWITCH}').focus()`);
  await page.key('Tab', 8); // CDP Shift modifier.
  check(await page.eval(`!document.activeElement.matches('${SWITCH}')`), 'Shift+Tab leaves the switch');
  await page.key('Tab');
  check(await page.eval(`document.activeElement.matches('${SWITCH}')`), 'Tab reaches the switch');

  // Exercise the real browser request first. Headless may reject it or leave it unanswered.
  await toggle();
  await page.waitFor(`document.querySelector('${STATUS}').getAttribute('aria-busy') === 'false'
    && ${fixture}.prompts.length === 1`, 'browser prompt settles');
  check(await page.eval(`${fixture}.prompts[0]`) && !calls().length, 'browser prompt has activation and no binding');
  await permission('prompt');
  await open();
  await page.eval(`document.querySelector('${SWITCH}').focus()`);

  // Model a dismissed prompt deterministically. CDP still controls the browser permission.
  await page.eval(`${fixture}.dismiss = true`);
  await page.key('Space');
  await page.waitFor(`${fixture}.prompts.length === 1`, 'keyboard prompt started');
  check((await switchState()).disabled && !(await switchState()).checked, 'pending is locked and off');
  await toggle();
  await page.eval(`${fixture}.dismissPrompt()`);
  await settled('Chưa có quyền thông báo', 'dismissal explains site settings');
  check(await page.eval(`${fixture}.prompts.length === 1 && ${fixture}.prompts[0]`),
    'permission is requested with transient user activation');
  check(!(await switchState()).checked && !(await switchState()).disabled && !calls().length,
    'dismissal leaves a usable switch without contacting the Gateway');
  await toggle();
  await page.waitFor(`${fixture}.prompts.length === 2 && ${fixture}.prompts[1]`, 'retry retains activation');
  await page.eval(`${fixture}.dismissPrompt()`);
  await settled('Chưa có quyền thông báo', 'dismissed again');
  // Return from settings without navigation or another opt-in.
  await permission('denied');
  await page.eval("document.dispatchEvent(new Event('visibilitychange'))");
  await settled(COPY.denied, 'denied replaces stale dismissal');
  check((await switchState()).disabled, 'denied permission disables enabling');
  await permission('granted');
  await page.eval("window.dispatchEvent(new Event('focus'))");
  await settled(COPY.off, 'permission recovers in the same tab');
  check(!(await switchState()).disabled && !(await switchState()).checked && !calls().length,
    'return does not prompt, subscribe or bind');
  await permission('denied');
  await page.eval("window.dispatchEvent(new Event('focus'))");
  await settled(COPY.denied, 'blocked again');
  await permission('granted');
  await page.click('#device-push-recheck');
  await settled(COPY.off, 'explicit recheck works without lifecycle events');
  check(!calls().length && await page.eval(`${fixture}.prompts.length === 2`), 'recheck is read-only');
  await page.eval("Object.defineProperty(navigator, 'onLine', {configurable:true, value:false})");
  await toggle();
  await settled('Chưa có kết nối mạng', 'offline');
  check(!calls().length, 'offline sends no request');
  await page.eval('delete navigator.onLine');

  // Subscribe failure, then register 503: neither reads as on and no subscription is left behind.
  await page.eval('window.__vinkPushFixtureState.failSubscribe = true');
  await toggle();
  await settled(COPY.subscribe, 'browser subscribe failure');
  check(!(await switchState()).checked && calls('register').length === 0
    && await page.eval('window.__vinkPushFixtureState.subscribes === 1'), 'AC-01 subscribe failure sends no registration');
  await page.eval('window.__vinkPushFixtureState.failSubscribe = false');
  push.state.fail.register = [503, 'push_unavailable'];
  await toggle();
  await settled(COPY.unavailable, 'register 503');
  check(!(await switchState()).checked && await until(() => double.subscription === null),
    'AC-01 a refused registration unsubscribes and never reports on');
  await page.waitFor(`navigator.serviceWorker.getRegistration('/').then(r => r?.active?.scriptURL === '${origin}/vink-service-worker.js'
    && r.scope === '${origin}/')`, 'AC-04 Product registration at the fixed URL and scope');

  // Network loss on register: one exact retry under the same command key.
  push.state.fail.register = 'network';
  await toggle();
  await settled(COPY.on, 'register retry enables push');
  const registers = calls('register').slice(-2);
  check(registers.length === 2 && registers[0].body.command.command_key === registers[1].body.command.command_key
    && registers.every(call => call.protobuf && call.body.subscription.endpoint.startsWith('https://push.invalid/')),
    'AC-01 register retries once with its command key, as Protobuf');
  check((await switchState()).checked && push.state.bindings.A?.active, 'switch is on only after the Gateway acknowledged');
  check(await page.eval(`!Object.entries(localStorage).some(([k, v]) => /push\\.invalid|p256dh|endpoint/.test(k + v))`),
    'AC-02 no endpoint or key in localStorage');

  // Return to the page: the browser subscription and the current binding are read again.
  push.state.calls.length = 0;
  await open();
  await settled(COPY.on, 'reload reads the subscription and binding');
  check(calls().map(call => call.op).join() === 'config', 'AC-02 a subscribed device reads one config');

  // Push in the foreground and with no Vink page open.
  const pushes = await deliver(page, origin);
  await pushes.send('{"v":1}');
  await page.waitFor(`navigator.serviceWorker.getRegistration('/').then(r => r.getNotifications({ tag: 'vink-inbox' }))
    .then(list => list.length === 1 && list[0].title === 'Vink' && list[0].body === 'Bạn có thông báo mới')`,
    'AC-03 foreground push shows the neutral notification');
  // CDP delivery can finish before showNotification. Observe each fallback
  // independently so neither the foreground push nor the previous case can pass it.
  const inbox = `navigator.serviceWorker.getRegistration('/').then(r => r.getNotifications({tag:'vink-inbox'}))`;
  for (const data of ['{"v":9,"title":"Tên riêng"}', '']) {
    await page.eval(`${inbox}.then(list => list.forEach(n => n.close()))`);
    await page.waitFor(`${inbox}.then(list => list.length === 0)`, 'previous push is gone');
    await page.goto('about:blank');
    await pushes.send(data);
    await open();
    await page.waitFor(`${inbox}.then(list => list.length === 1 && list[0].data?.v === 0 &&
      list[0].title === 'Vink' && list[0].body === 'Bạn có thông báo mới')`,
      'AC-03 neutral background push with ' + (data ? 'unknown version' : 'empty payload'));
  }
  check(calls().every(call => call.op === 'config'), 'AC-03 a push reaches no Vink API');
  await page.eval(`navigator.serviceWorker.getRegistration('/').then(r => r.getNotifications()).then(list => list.forEach(n => n.close()))`);

  // A → B on the same browser: permission and subscription do not opt B in.
  push.state.calls.length = 0;
  await controlled.change('B');
  await settled(COPY.off, 'account B sees the device off');
  check(calls().every(call => call.op === 'config') && !(await switchState()).checked,
    'AC-02 granted permission and A’s subscription do not enable B');
  const before = await page.eval('window.__vinkPushFixtureState.unsubscribes');
  await toggle();
  await settled(COPY.on, 'B enables with its own subscription');
  check(await page.eval(`window.__vinkPushFixtureState.unsubscribes === ${before} + 1`)
    && calls('register').at(-1).body.command.installation_scope === 'installation-B',
    'AC-02 B unsubscribes A’s subscription and registers a fresh one');
  await controlled.change('A');
  await settled(COPY.off, 'returning to A reads A’s current binding');

  // Turning off revokes the current generation and removes the browser subscription.
  await controlled.change('B');
  await settled(COPY.on, 'B is on');
  await permission('denied');
  await page.eval("window.dispatchEvent(new Event('focus'))");
  await settled('Trình duyệt đang chặn thông báo nên', 'bound but denied can revoke');
  check(!(await switchState()).disabled && (await switchState()).checked, 'can still turn off');
  await toggle();
  await settled(COPY.denied, 'B turns push off');
  await permission('granted');
  await page.eval("window.dispatchEvent(new Event('focus'))");
  await settled(COPY.off, 'off after reallowing permission');
  const revoke = calls('revoke').at(-1);
  check(revoke?.body.command.expected_binding_generation && await until(() => double.subscription === null) && !push.state.bindings.B.active,
    'AC-02 off revokes the bound generation and unsubscribes');

  // Environment capability closed.
  push.state.capability = 'disabled';
  await toggle();
  await settled(COPY.unavailable, 'disabled capability');
  check((await switchState()).disabled && double.subscription === null, 'AC-01 disabled capability creates no subscription');
  push.state.capability = 'available';
  await page.click('#device-push-recheck');
  await settled(COPY.off, 'retry available after capability reset');
  check(!(await switchState()).disabled && !double.subscription, 'recheck does not subscribe');

  // Unsupported browsers and iPhone/iPad Safari before Home Screen.
  double.mode = 'none';
  await install();
  await open();
  await settled(COPY.unsupported, 'unsupported browser');
  await page.send('Emulation.setUserAgentOverride', { userAgent:
    'Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1' });
  await open();
  await settled(COPY.homeScreen, 'iOS Safari before Home Screen');
  check(await page.eval(`document.querySelector('.vk-notif-device__guide')?.textContent.includes('Thêm vào MH chính')`),
    'AC-01 iOS shows the Home Screen guide');
  await page.send('Emulation.setUserAgentOverride', { userAgent: '' });
  double.mode = 'push';
  await install();

  // 320 CSS px with 200% text: no horizontal overflow, the switch keeps a 44 px target.
  await page.send('Emulation.setDeviceMetricsOverride', { width: 320, height: 640, deviceScaleFactor: 1, mobile: true });
  await open();
  await page.eval(`document.documentElement.style.fontSize = '200%'`);
  check(await page.eval(`(() => {
    const target = document.querySelector('${SWITCH}').closest('label').getBoundingClientRect();
    return document.documentElement.scrollWidth <= innerWidth && target.height >= 44
      && [...document.querySelectorAll('.vk-notif-device *')].every(node => node.getBoundingClientRect().right <= innerWidth + 0.5);
  })()`), 'LayoutSpec device switch fits 320 px at 200% text with a 44 px target');
  await page.eval(`document.documentElement.style.fontSize = ''`);
  await page.send('Emulation.clearDeviceMetricsOverride');

  // #1152 evidence: the new place in Settings, on the browser double (not a real push service).
  for (const [width, height, theme] of [[390, 844, 'light'], [1440, 900, 'dark']]) {
    await page.viewport(width, height);
    await open();
    await page.eval(`document.documentElement.dataset.theme = '${theme}';
      document.querySelector('#notification-settings').scrollIntoView({ block: 'center', behavior: 'instant' });
      new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))`);
    await page.capture(`settings-notifications-${width}-${theme}`, {
      scenario: '#1152', requestedScene: { width, height, scale: 100, theme },
      boundary: 'Chrome-CDP-push-double',
      requiredTargets: ['#notification-settings', SWITCH, STATUS],
    });
  }
  await page.eval("delete document.documentElement.dataset.theme");
  // Signing out removes the section with the private scope; nothing prompts.
  const prompts = await page.eval(`${fixture}.prompts.length`);
  await controlled.change(null);
  await page.waitFor(`!document.querySelector('#notification-settings, ${SWITCH}')`, '#1152 logout removes the device section');
  check(await page.eval(`${fixture}.prompts.length === ${prompts}`), '#1152 AC-04 logout never prompts');
  await controlled.change('A');
  await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier: double.script });
  await permission('prompt');
  assert.ok(true);
}

async function deliver(page, origin) {
  await page.send('ServiceWorker.enable');
  let registrationId = null;
  page.cdp.listeners.push(event => {
    if (event.sessionId !== page.sessionId || event.method !== 'ServiceWorker.workerRegistrationUpdated') return;
    const match = event.params.registrations.find(r => r.scopeURL === `${origin}/` && !r.isDeleted);
    if (match) registrationId = match.registrationId;
  });
  await page.send('ServiceWorker.disable');
  await page.send('ServiceWorker.enable');
  const deadline = Date.now() + 10_000;
  while (!registrationId && Date.now() < deadline) await new Promise(resolve => setTimeout(resolve, 50));
  assert.ok(registrationId, 'CDP sees the Product registration');
  return { send: data => page.send('ServiceWorker.deliverPushMessage', { origin, registrationId, data }) };
}
