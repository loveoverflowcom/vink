# Durable writes: transactions, migrations, workers

Open when a change adds or edits SQL, a migration, a lock, a retry, a job or an outbox event.

## Transactions and concurrency

- Enforce concurrency in a constraint or a conditional write. A read followed by a write outside one
  transaction guarantees nothing. Drafts use optimistic versions; shared transitions use locks or CAS.
- Re-read authority, revision/hash, decision version and expected generation in the transaction that
  writes. A check made before it is only a preview.
- Commit a state change with its audit row and outbox event in one transaction.
- Follow the lock order of the owner you touch; a different order can deadlock another writer.
- Pattern to copy: `PgStore::save_draft` in `persistence/postgres.rs`. It takes the locked standing
  fence (`require_active`), then puts owner, version and the active-publication guard into one
  conditional `UPDATE`. The follow-up read only classifies a write that did not happen, for that owner.
- Measure a query before adding an index or a cache.

## Migrations

Never edit an applied migration. Add a new one with a recovery path. Seed data stays in `dev_seed.rs`.

## Workers and outbox

- Claim jobs in a short transaction and run network calls outside database locks.
- At the commit that applies a result, check lease/version, automation mode and subject state again.
- Define attempts, deadline, retryable errors and crash recovery.
- Provider and AI output is bounded, untrusted input. An outage never authorizes publication.
- An outbox gives local durability, not remote exactly-once. Reconcile an uncertain create, bind a
  stable subject ID and generation, and state what the remote side actually fences.

## Evidence

Use real PostgreSQL with two connections in a controlled order: concurrent writes, a stale version,
another owner, and rollback. For a job, name the failure point and test restart, reclaim and a late
result. Withdrawn and private content must stay hidden after the commit. A fake store or a model
proves none of this.
