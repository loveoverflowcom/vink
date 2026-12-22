# Caller first, then contract, owner and the smallest implementation

Open when a change adds or tightens an authority boundary: a new credential, surface or privileged caller.
The sequence is worked on #744 (one principal, two sessions). Each step decides what the next may assume.

## 1. Caller and the case that must be refused

Write the usage before any type: who calls, with what, and the denial that matters most.

> The same admin signs in to Product and to platform administration. Each credential works only where it was
> issued. Logging out of one leaves the other. A Moderator with only a Works grant cannot enter
> administration. A Product Bearer presented at the Staff entrance is refused, not exchanged. If Identity is
> down, the answer is "unavailable", never "anonymous".

The denials are the design. List them as `Actor × Purpose × Carrier × Origin × Scope × Target × State`: wrong
purpose, wrong carrier (cookie plus Bearer, two cookies), wrong origin, stale seat, and dependency failure kept
distinct from rejection.

## 2. Contract

State only what crosses the boundary, with an example per denial.

- Identity RPC: an optional `purpose` on verify and issuance. Absent means `product`, so old callers keep
  their meaning. The answer echoes `session.purpose`; a Staff caller requires it.
- App HTTP: Staff routes and a `__Host-` cookie on another host, with a minimal projection for display only.
- Fixtures for allow and deny on both sides (`verify.authenticated.staff.json`,
  `verify.rejected.wrong_purpose.json`, `staff.session.*.json`).

Write the compatibility matrix now: old provider with new caller, and new provider with old caller, must each
fail closed or keep working.

## 3. Owner and the check

Give each fact one owner and say where it is checked.

| Fact | Owner | Checked |
| --- | --- | --- |
| Which purpose a credential was issued for | Identity (immutable column, prefix, hash domain) | every verify |
| Binding, suspension, deletion, admin seat | App | every Staff request, again at each admin commit |
| Which surface the browser is on | the App's origin seam per router | every request with `Origin` |

Nothing the browser sends (host, path, role, scope) owns authority. A cache or projection is never the check.

## 4. Smallest implementation

Extend existing owners before adding structure.

- Identity: one column with a default and a trigger, not a second sessions table, because one revocation
  transaction and one prune then cover both purposes. A distinct prefix and hash domain make the old verifier
  unable to match a Staff row.
- App: one module next to the Product auth routes (`http/auth/staff.rs`) and one extractor (`StaffAdmin`). No new
  crate, service or auth framework.
- A trait method only where a second implementation exists: `IdentityResolver::verify_staff` has the
  Identity-backed resolver and the test resolvers that script Identity.

A module is enough while every caller shares the crate, build target and owner's types. A package needs a second
target (WASM and server), a caller that must not see the rest (`vink-web-auth`, #733), or a dependency that would
otherwise point upward. Check that claim with [physical design](physical-design.md).

## Evidence for this example

Name the boundary each claim needs: Identity PostgreSQL tests for purpose, revocation and rollback; App tests with
a fake Identity on a Unix socket for carriers and outages; App PostgreSQL tests for seats, grants and standing; two
real binaries end to end. See [Phiên Product và Staff](../../../../docs/domains/accounts/staff-session.md).
