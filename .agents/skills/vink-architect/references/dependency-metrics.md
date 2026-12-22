# Dependency and build metrics

Open when a decision makes a claim about coupling, closure or rebuild cost. Numbers locate places to
investigate. They are never a pass/fail score, a target or a combined "architecture score". Compare only within
the same node universe, target, feature flags and edge kind (`normal`, `dev` or `build`). Neither an import scan
nor `cargo tree` is complete alone: re-exports, macros, `cfg` and runtime dispatch cross them.

| Metric | Scope & units | Method | Limitations / anti-gaming |
| --- | --- | --- | --- |
| **Fan-in (`Ca`), fan-out (`Ce`) & Instability `I = Ce / (Ca + Ce)`** | Direct edges in a fixed module or crate universe; `Ca`, `Ce` = count, `I` in `[0, 1]` unitless (**undefined when `Ca + Ce = 0`**) | Count direct edges from `cargo tree --depth 1` / `--invert --depth 1` or module graph | Edge adapters (`http`, `server`, entry binaries) lawfully have `I` near `1`; adding dummy callers or traits to lower `I` is gaming |
| **Cycles / SCCs** | Strongly connected components with size > 1 (count & member size) | Cargo rejects crate cycles; inspect intra-crate `use` graph / owner `levels` tests | Acyclic is necessary, not sufficient; deep acyclic chains still carry large closures |
| **Closure, reverse closure & depth** | Transitive reachable nodes, upstream dependents & longest DAG path (count) for fixed target/features | `cargo tree -p <pkg> -e normal` and `cargo tree --workspace -e normal --invert <pkg>` | Reverse closure is a structural blast-radius proxy, **not** the crates a command rebuilds: it counts members that command skips and, on `normal` edges, misses dev/build edges (`vink-app` tests dev-depend on `vink-web` even API-only) |
| **Lakos `CCD`, `ACD`, `NCCD`** | `CCD` = sum of reachable set sizes (including self) over all `N` components; `ACD = CCD / N`; `NCCD` normalized to a balanced binary tree of `N` | Compute on one fixed component definition before and after | Adding an insulating component usually **raises** `CCD`; `ACD`/`NCCD` still depend on granularity—never chase lower `CCD` blindly |
| **Build & artifact cost** | Compilation-unit critical path & concurrency; wall time (s), sampled RSS (KiB), disk & raw/Brotli bytes | `cargo check/build --locked -p <pkg> --timings` (`target/cargo-timings/`); [local resource budget](../../../../docs/engineering/local-resource-budget.md) & [Web perf baseline](../../../../docs/engineering/web-performance-baseline.md) (`#497` when landed) | Compare only with identical profile, target, features, toolchain, host, stated warm/cold/incremental cache and no competing heavy job; never claim build/perf gains from a graph diagram |

```bash
# Structural reverse closure on normal edges (not the set a command rebuilds).
cargo tree --locked --workspace -e normal --invert vink-work-view-policy --prefix none | sort -u
# Direct fan-out of one crate (normal edges).
cargo tree --locked -p vink-identity -e normal --depth 1
# Raw intra-crate module edges; also hits comments/tests/macros, so inspect hits directly.
grep -rhoE 'crate::[a-z_]+' services/vink-identity/src | sort | uniq -c
# Actual compilation-unit critical path and concurrency (writes target/cargo-timings/).
cargo check --locked -p vink-identity --timings
```

If builds or artifacts were not measured under comparable conditions, report them as `NOT_RUN`
rather than inferring speedups from crate or module counts.
