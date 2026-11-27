# mesmer — benchmarks

Measured 2026-11-27 on primo (13th Gen Intel Core i7-13620H, 16 threads,
62 GiB RAM, cargo 1.100.0). Primo was under multi-lane load that night
(load average in the tens), so these are baselines, not peaks.

Base for this work is the `pax/mesmer-r3-20261122` tip (a576850) — the
repo's `main` is stale per the estate record. The `.well-known/server.json`
surface was not touched.

## Workloads (`benches/hot_paths.rs`, hand-rolled on `std::time`)

Sessions run with `MESMER_DATA_DIR` pointed at a throwaway store dir
(the server refuses to guess a data directory).

- `cold_start_discover`: spawn the server, send `server/discover`, await
  the response; 10 spawns.
- `tools_list`: `tools/list` over one warm stdio session; 20 warmup +
  200 measured requests.
- `tool_call_canon_show`: `tools/call canon_show {}` (read-only, serves
  the embedded canon) over the same warm session; 20 warmup (mixed with
  tools/list) + 200 measured requests.

## Results

| Workload | µs/op | ops/s |
|---|---|---|
| cold_start_discover | 3,550.6 | 282 |
| tools_list | 592.4 | 1,688 |
| tool_call_canon_show | 391.3 | 2,556 |

## Example

`examples/stdio_session.rs` drives one modern-era session (discover →
tools/list → `canon_show`): server mesmer 1.0.0, 9 tools, `canon_show`
isError=false with the canon class summary.

## Gates (2026-11-27)

- `cargo build --examples` clean; example run green.
- `cargo bench --bench hot_paths` ran to the numbers above.
- `cargo test`: 122 passed / 0 failed.
- `cargo clippy` on the added files: clean. rustfmt applied to the
  added files only.
