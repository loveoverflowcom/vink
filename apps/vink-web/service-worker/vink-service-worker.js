// Vink Product Service Worker (#940), served at /vink-service-worker.js with scope "/".
// Push only: no fetch listener, no cache, no network. Every push shows the same neutral
// notification without reading Vink data, and a click opens the fixed inbox route, where
// the Gateway applies the current session. #204 may extend this registration for the offline
// shell; it must not cache session or inbox responses here.
'use strict';

const INBOX_PATH = '/notifications';
const TITLE = 'Vink';
const BODY = 'Bạn có thông báo mới';
const TAG = 'vink-inbox';

// V1 payload is `{"v":1}`. A missing, malformed or newer payload still shows the same copy:
// a user-visible push must always display something, and the payload carries no content.
function payloadVersion(data) {
  if (!data) return null;
  try {
    const value = data.json();
    return value && value.v === 1 ? 1 : null;
  } catch {
    return null;
  }
}

function notificationFor(data) {
  return [TITLE, { body: BODY, tag: TAG, renotify: true, lang: 'vi', data: { v: payloadVersion(data) ?? 0 } }];
}

async function openInbox(clients, origin) {
  const target = new URL(INBOX_PATH, origin);
  const windows = await clients.matchAll({ type: 'window', includeUncontrolled: true });
  // Reuse a tab already on the inbox. Other tabs keep their page (and unsaved text).
  const inbox = windows.find(client => {
    const url = new URL(client.url);
    return url.origin === target.origin && url.pathname === target.pathname;
  });
  if (inbox) return inbox.focus();
  return clients.openWindow(target.href);
}

self.addEventListener('install', () => self.skipWaiting());

self.addEventListener('push', event => {
  event.waitUntil(self.registration.showNotification(...notificationFor(event.data)));
});

self.addEventListener('notificationclick', event => {
  event.notification.close();
  event.waitUntil(openInbox(self.clients, self.location.origin));
});
