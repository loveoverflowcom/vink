# Caller first, then contract, owner and the smallest implementation

Use this reference when a change adds or tightens an authority boundary: a new kind of
credential, a new surface, a new privileged caller. It works through one sequence on the
#744 case (one principal, two sessions). Each step decides what the next one may assume.

## 1. Caller and the case that must be refused

Write the usage before any type. Name who calls, with what, and the denial that matters most.

> The same admin signs in to Product and to platform administration. Each credential works only
> where it was issued. Logging out of one leaves the other. A Moderator with only a Works grant
> cannot enter administration. A Product Bearer presented at the Staff entrance is refused, not
> exchanged. If Identity is down, the answer is "unavailable", never "anonymous".

The denials are the design: wrong purpose, wrong carrier (cookie plus Bearer, two cookies),
wrong origin, stale seat, and dependency failure kept distinct from rejection.

## 2. Contract

State only what crosses the boundary, as wire or call shapes, with an example per denial.

- Identity RPC: an optional `purpose` on verify and issuance; absent means `product`, so old
  callers keep their meaning. The answer echoes `session.purpose`; a Staff caller requires it.
- App HTTP: Staff routes and a `__Host-` cookie on another host; a minimal projection for
  display only.
- Fixtures for allow and deny on both sides (`verify.authenticated.staff.json`,
  `verify.rejected.wrong_purpose.json`, `staff.session.*.json`).

Compatibility belongs here, not later: old provider × new caller and new provider × old caller
must each fail closed or keep working. Write that matrix with the contract.

## 3. Owner and the check

Give each fact one owner and say where it is checked.

| Fact | Owner | Checked |
| --- | --- | --- |
| Which purpose a credential was issued for | Identity (immutable column, prefix, hash domain) | every verify |
| Binding, suspension, deletion, admin seat | App | every Staff request, again at each admin commit |
| Which surface the browser is on | the App's origin seam per router | every request with `Origin` |

Nothing the browser sends (host, path, role, scope) is an owner of authority. A cache or a
projection is never the check.

## 4. Smallest implementation

Extend the existing owners before adding structure:

- Identity: one column with a default and a trigger, not a second sessions table, because one
  revocation transaction and one prune then cover both purposes. A distinct prefix and hash
  domain make the old verifier unable to match a Staff row.
- App: one module next to the Product auth routes (`http/auth/staff.rs`) and one extractor
  (`StaffAdmin`) for the next PR's callers. No new crate, service or auth framework.
- A trait method only where a real second implementation exists: `IdentityResolver::verify_staff`
  is implemented by the Identity-backed resolver and by test resolvers that script Identity.

## When a module is enough, and when a package or trait is justified

A module is enough while every caller lives in the same crate and build target, and the code
shares the owner's types. Here, the Staff routes need the App's state, directory and moderation
store; a separate crate would only re-export them.

A package is justified when a target or caller proves it: a second build target (WASM versus
server), a caller that must not see the rest (`vink-web-auth` must not depend on UI or service
crates, #733), or a dependency that would otherwise point upward. A trait is justified by two
real implementations or a seam a test must replace (a resolver scripted in PostgreSQL tests),
not by symmetry. Check the claim against the real graph with
[physical design](physical-design.md).

## Evidence for this example

Name the boundary each claim needs: Identity PostgreSQL tests for purpose, revocation and
rollback; App tests with a fake Identity on a Unix socket for carriers and outages; App
PostgreSQL tests for seats, grants and standing; two real binaries end to end. See
[Phiên Product và Staff](../../../../docs/domains/accounts/staff-session.md).

## API surfaces, SSOT and tooling restraint

Keep Product (`/api/v1`), Staff (`/api/v1/staff`) and Private RPC (`vink-identity`,
`vink-notifications` over Unix sockets) strictly separated. Assign one canonical owner per data
kind—business rules in domain docs/decisions, wire shapes in provider contracts + dual-side JSON
fixtures, and static references as generated views—instead of introducing a competing OpenAPI SSOT.
Do not add runtime OpenAPI proc-macros, shared service-to-frontend DTO crates or external public
API commitments unless a real caller and build boundary justify them; see
[API contracts](../../vink-engineering/references/api-contracts.md).
