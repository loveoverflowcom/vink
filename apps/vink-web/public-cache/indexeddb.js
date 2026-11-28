// #203: storage only. No fetch, credentials, DOM, HTTP validators or retry coordinator.
// ACK is transaction.complete, never request.success. See public-read-freshness.md.
export const DATABASE = 'vink-public-snapshots';
export const VERSION = 2;
const STORES = ['meta', 'snapshots'];
const TIMEOUT = 1500;

export class IndexedDbStorage {
  constructor(reduce) { this.reduce = reduce; this.opening = null; this.db = null; this.failed = false; this.invalidated = false; }
  async open() {
    if (this.failed) return null;
    if (this.db) return this.db;
    this.opening ??= new Promise(resolve => {
      let request, settled = false;
      const finish = db => {
        if (settled) { db?.close(); return; }
        settled = true; clearTimeout(timer);
        if (!db) this.failed = true;
        this.db = db; resolve(db);
      };
      const timer = setTimeout(() => finish(null), TIMEOUT);
      try { request = indexedDB.open(DATABASE, VERSION); } catch { finish(null); return; }
      request.onblocked = () => finish(null);
      request.onerror = () => finish(null);
      request.onupgradeneeded = () => {
        if (settled) { request.transaction.abort(); return; }
        // Deliberate v1 -> v2 discard migration in this dedicated public namespace only.
        for (const name of STORES) if (request.result.objectStoreNames.contains(name)) request.result.deleteObjectStore(name);
        request.result.createObjectStore('snapshots', { keyPath: 'key' });
        request.result.createObjectStore('meta').put({ incarnation: crypto.randomUUID(), epoch: 0, sequence: 0, seen_at_ms: Date.now() }, 'state');
      };
      request.onsuccess = () => {
        const db = request.result;
        db.onversionchange = () => { this.invalidated = true; this.failed = true; this.db = null; db.close(); };
        db.onclose = () => { this.failed = true; this.db = null; };
        finish(db);
      };
    });
    return this.opening;
  }
  async run(op) {
    if (this.invalidated && op.kind === 'current') return false;
    const db = await this.open();
    if (!db || this.failed) return null;
    return new Promise(resolve => {
      let tx, result = null, settled = false;
      const finish = value => { if (!settled) { settled = true; clearTimeout(timer); resolve(value); } };
      const timer = setTimeout(() => {
        try { tx?.abort(); } catch { /* already finished */ }
        this.failed = true; db.close(); finish(null);
      }, TIMEOUT);
      try {
        // Readwrite serializes barriers/capture/write and cleanup across connections. Requests
        // are enqueued synchronously from IDB callbacks; never await within a transaction.
        tx = db.transaction(STORES, 'readwrite', { durability: 'strict' });
        tx.oncomplete = () => finish(result);
        tx.onabort = () => finish(null);
        tx.onerror = () => {}; // abort is the only failure settlement; no payload logging.
        const m = tx.objectStore('meta').get('state');
        m.onsuccess = () => {
          const apply = rows => {
            try {
              const next = JSON.parse(this.reduce(JSON.stringify(m.result), JSON.stringify(rows), JSON.stringify(op), Date.now(), location.origin));
              result = next.result;
              tx.objectStore('meta').put(next.meta, 'state');
              // Metadata checks must not rewrite megabytes or need payload quota on each
              // lifecycle event. A detected clock rollback still atomically clears all rows.
              if (next.reset || (op.kind !== 'capture' && op.kind !== 'current')) {
                const store = tx.objectStore('snapshots');
                store.clear();
                for (const row of next.rows) store.put(row);
              }
            } catch { tx.abort(); }
          };
          if (op.kind === 'capture' || op.kind === 'current') apply([]);
          else {
            const r = tx.objectStore('snapshots').getAll();
            r.onsuccess = () => apply(r.result);
          }
        };
      } catch { finish(null); }
    });
  }
  close() { this.failed = true; this.db?.close(); this.db = null; }
}


let channel;
export function listen(callback) {
  try {
    channel ??= new BroadcastChannel(DATABASE);
    channel.onmessage = callback;
  } catch { /* The next lifecycle check still reads durable metadata. */ }
}
export function announce() {
  try { channel?.postMessage('barrier'); } catch { /* A hint is optional. */ }
}
