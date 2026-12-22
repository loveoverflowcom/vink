# API contracts

Open when adding, changing or retiring an HTTP v1 route or a private RPC.
[API engineering](../../../../docs/engineering/api-engineering.md) owns the three surfaces,
compatibility classes and delivery order. The
[Protobuf guide](../../../../docs/engineering/protobuf-guide.md) owns schema and codegen commands.

## Small additive change

1. Search the [operation catalog](../../../../services/vink-app/contracts/http/v1/catalog.toml) by path
   for the owner, fixtures and `test_selector`. Find every caller in `apps/`, `services/` and `xtask/`.
2. Write one success and each refusal this caller can meet before naming a DTO. A new business
   operation starts in Protobuf. An existing JSON operation keeps its serializer and fixtures until its
   slice of the [migration](https://github.com/loveoverflowcom/vink/issues/884) is qualified.
3. Implement domain outcome → use case → persistence → handler. Private and Staff responses are
   `no-store`.
4. Update provider fixtures, each consumer's decoder and the catalog together. Then run
   `cargo xtask api-reference`, plus `cargo xtask proto generate` when a schema changed.
5. Run `cargo xtask verify static api` and `cargo xtask verify api contract --domain <d>`. Add
   `verify api pg --domain <d>` when the claim depends on commit-time authority, a lock or CAS, and
   `verify api live --scenario <s>` when it crosses processes. Browser E2E comes after these.

## Open by condition

| The change | Open |
| --- | --- |
| Adds a credential, a surface or a privileged caller | [Caller-first contract](../../vink-architect/references/caller-first-contract.md): start from the refused case |
| Differs in credential, Origin or cache between Product, Staff and RPC | [Three surfaces](../../../../docs/engineering/api-engineering.md#ba-bề-mặt); Staff permissions in the [Staff router](../../../../docs/domains/moderation/staff-router.md) |
| Changes behavior, breaks a wire shape, retires a route or fixes a security hole | [Compatibility and order](../../../../docs/engineering/api-engineering.md#tương-thích-và-thứ-tự-triển-khai): callers, rollout and rollback before editing |
| Adds or migrates a Protobuf operation | [Procedure](../../../../docs/engineering/protobuf-guide.md#3-quy-trình-thêm-hoặc-di-chuyển-một-thao-tác-sang-protobuf) |

## Rules a diff must keep

- **Surfaces.** Never accept a Product credential on Staff or the reverse, and never fall back to
  another surface after a refusal. A UI projection such as `CurrentAccount` is not authority. Staff
  mutations check the seat again at commit. Private RPC stays on Unix sockets, checks the peer UID and
  never appears over TCP, in a browser bundle or in Try-it docs.
- **Meaning.** Domain docs and effective decisions own business rules; the provider owns the schema and
  fixtures; generated references are never edited by hand. Consumers map wire types to local types in
  their adapter, so wire types stay out of domain logic and reusable UI.
- **Evolution.** Published field numbers stay stable; removed numbers and names are reserved. Keep
  absent, default and explicit clear separate when their effects differ. Define how each side treats
  unknown fields and enum values. Test old client with new provider and the reverse across the rollout
  window, including malformed and oversized bodies.
- **Negotiation.** Product and Staff negotiate with `Accept` and `Content-Type`, decode by the actual
  response type and keep status, cookies, Origin and cache semantics. A negotiated cacheable route sends
  `Vary: Accept` and a validator per representation; check access before the `ETag`.
- **Uncertain writes.** Reconcile by command ID, receipt or a fresh read before retrying. Never switch
  codec and resend a command after a timeout.
- **Retiring and security.** Prove zero callers, then test the documented `404` or `410`. A security fix
  fails closed at once; no alias may keep a purpose, origin or authority bypass.
- **Tooling.** Generators and renderers stay in `xtask/` or build tooling. No proc-macro schema crate in
  a service or WASM app, no shared service-to-frontend DTO crate and no Vink–Cantos package.

Schema validation and fixture parity never prove locks, CAS or authorization at commit.
