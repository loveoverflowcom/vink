// Page side of image preparation: a lazy worker, one picture at a time, and an owner that can let go
// of one picture or of everything. The caller decides what to upload; nothing here can send a file.

import { MAX_BYTES, type ImageMime, type PrepareFailure } from './container';

export interface Prepared {
  /** Upright, without private metadata, at most 1,920 × 1,920 pixels by area. */
  blob: Blob;
  /** Read from the bytes, not from the request to the encoder. */
  mime: ImageMime;
  width: number;
  height: number;
}

export type Outcome =
  | ({ status: 'ready' } & Prepared)
  | { status: 'failed'; code: PrepareFailure }
  | { status: 'cancelled' };

export type WorkerRequest = { id: number; file: Blob } | { cancel: number };
export type WorkerReply = { id: number } & Outcome;

export interface ImageJob {
  /** Settles once and never rejects. */
  readonly outcome: Promise<Outcome>;
  /** Object URL of the prepared picture, owned by this job until `release`. */
  previewUrl(): string | undefined;
  /** Cancels waiting or running work, or drops a finished picture. Other jobs carry on. */
  release(): void;
}

export interface ImagePreparer {
  prepare(file: Blob): ImageJob;
  /** Releases every job and stops the worker. Call it when the owner or the surface goes away. */
  dispose(): void;
}

/** A stuck codec must not hold the pictures behind it. */
const TIME_LIMIT_MS = 30_000;

interface Job {
  id: number;
  file: Blob | undefined;
  settle: (outcome: Outcome) => void;
  release: () => void;
}

export function createImagePreparer(): ImagePreparer {
  const held = new Set<Job>();
  const waiting: Job[] = [];
  let running: Job | undefined;
  let worker: Worker | undefined;
  let watchdog = 0;
  let lastId = 0;
  let disposed = false;

  const stopWorker = () => {
    clearTimeout(watchdog);
    worker?.terminate();
    worker = undefined;
    running = undefined;
  };

  const fail = (code: PrepareFailure) => {
    const job = running;
    stopWorker();
    job?.settle({ status: 'failed', code });
    next();
  };

  const startWorker = (): Worker => {
    // Same origin and same folder as this bundle: the edge's `worker-src 'self'` refuses blob URLs.
    const started = new Worker(new URL('./vink-image-worker.js', import.meta.url));
    started.onmessage = ({ data }: MessageEvent<WorkerReply>) => {
      if (worker !== started || data.id !== running?.id) return;
      const { id: _, ...outcome } = data;
      clearTimeout(watchdog);
      const job = running;
      running = undefined;
      job.settle(outcome);
      next();
    };
    const broken = (event: Event) => {
      event.preventDefault();
      if (worker === started) fail('worker_unavailable');
    };
    started.onerror = broken;
    started.onmessageerror = broken;
    return started;
  };

  const next = () => {
    if (running || disposed) return;
    running = waiting.shift();
    if (!running) return;
    try {
      worker ??= startWorker();
      worker.postMessage({ id: running.id, file: running.file! } satisfies WorkerRequest);
    } catch {
      fail(typeof Worker === 'undefined' ? 'unsupported_browser' : 'worker_unavailable');
      return;
    }
    watchdog = window.setTimeout(() => fail('timed_out'), TIME_LIMIT_MS);
  };

  const prepare = (file: Blob): ImageJob => {
    let resolve!: (outcome: Outcome) => void;
    const outcome = new Promise<Outcome>((settled) => (resolve = settled));
    let ready: Blob | undefined;
    let url: string | undefined;
    let settled = false;
    const job: Job = {
      id: ++lastId,
      file,
      settle: (result) => {
        if (settled) return;
        settled = true;
        job.file = undefined;
        if (result.status === 'ready') ready = result.blob;
        else held.delete(job);
        resolve(result);
      },
      release: () => {
        held.delete(job);
        if (url) URL.revokeObjectURL(url);
        url = ready = undefined;
        if (settled) return;
        const place = waiting.indexOf(job);
        if (place >= 0) waiting.splice(place, 1);
        // The slot frees when the worker answers, so two pictures never share its memory.
        else if (running === job) worker?.postMessage({ cancel: job.id } satisfies WorkerRequest);
        job.settle({ status: 'cancelled' });
      },
    };
    held.add(job);
    if (disposed) job.release();
    else if (!file.size) job.settle({ status: 'failed', code: 'corrupt' });
    else if (file.size > MAX_BYTES) job.settle({ status: 'failed', code: 'file_too_large' });
    else {
      waiting.push(job);
      next();
    }
    return {
      outcome,
      previewUrl: () => (url ??= ready && URL.createObjectURL(ready)),
      release: job.release,
    };
  };

  return {
    prepare,
    dispose() {
      disposed = true;
      for (const job of held) job.release();
      stopWorker();
    },
  };
}
