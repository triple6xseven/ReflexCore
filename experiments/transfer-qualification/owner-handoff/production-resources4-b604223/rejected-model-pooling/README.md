# REJECTED: inventory HttpClient reuse across authoritative observations

Pinned baseline b604223f92fa3badcb3fac6b9eb2aa2946b49032,
tools/ReflexCore-Models.ps1. Neither candidate is suitable for adoption.
No patch to apply, no production changes and no provider/session/model run.
Sources after.ps1 and after-close.ps1 are rejected research snapshots only.

## Why rejected (physical counterexample)

The old implementation creates/disposes a new HttpClient and connection for
each inventory request. A tempting optimization reuses a read-only GET client
within the PowerShell invocation, preserving response cap, timeout, proxy/
redirect guard and no cross-call cookies. POSTs and their completion witness
stay untouched.

In replacement-fixture.py an old loopback listener accepts the first GET,
then closes its listening socket (but keeps that accepted connection open).
A new provider binds the identical port before the old provider returns the
first response. The second GET must reach the current listener. The fixture
intentionally ignores a request Connection: close header and leaves the old
accepted socket open, which models the untrusted/misbehaving old listener.

| Actual observation | First GET | Second GET |
|---|---|---|
| old fresh HttpClient | old:instance | new:instance |
| reused GET client | old:instance | old:instance |
| reused client + request Connection: close | old:instance | old:instance |

The close variant's two request headers are explicitly "close"; nevertheless
the .NET client reuses the accepted socket when the old service ignores it.
See replacement-results.json. In the actual Watch path, status may cause
lease clearance, return "ended", or reassert keepalive; other authoritative
GETs also influence owner/cleanup decisions. Stale observation of the former
provider while a fresh POST reaches the replacement is a material safety/
semantic regression. Do not pool these requests without a proven current
provider identity/connection boundary. List-only cold reuse was not useful.

## Positive nominal-case evidence, invalidated by counterexample

PowerShell 7.7.1 Linux against owned synthetic HTTP/1.1 keepalive fixture, four
paired/alternated invocations. No actual Ollama. Warm package uses 80 GETs
after two cold GETs. Process-wide .NET allocated bytes and process CPU time
are measured separately from startup, not peak resident RAM. No Windows
PowerShell 5.1 execution, actual model load or token speed claim.

Original pooled candidate:
- warmed wall median 92.545→46.116 ms, CPU126.321→91.047 ms;
- allocated bytes 13,255,924→8,974,496; 82 GET requests and bodies identical;
- physical TCP connections 82→1; cold first two GET allocations and timing
  worsen (2,481,648→2,888,532 B, wall75.577→81.700ms).
- Nominal tests preserve HTTP302 rejection/no redirect, no cookie carry,
  declared and chunked 524288-byte cap, timeout/recovery, two separate
  admitted POSTs and exact completion bytes. Timeout exception text changes
  from HttpClient.Timeout to CTS cancellation; Watch handles fixed status/
  lease-watch failure, not exact message text. No adoption on replacement.

Request Connection: close variant restricted to Watch /api/ps 5-second GET,
uses same HttpClient.Timeout property. Nominal server honors close:
- both make 82 requests over 82 connections; warm wall median109.621→99.702ms,
  CPU139.767→129.090ms, allocated13,212,540→9,874,980 B;
- cold allocations 2,560,336→2,822,108 B; mixed latency tails;
- nominal controls preserve exact 5s header/body timeout text and caps,
  List action remains unpooled, no cookie carry/redirect or changed POST body.
  On actual replacement counterexample, server ignoring close still lets old
  connection be reused. No adoption regardless of nominal resource gain.

Both original documented SelfTest invocation styles pass on portable host;
conflicting action exits nonzero. This is not a native Windows qualification.

## Reproduce

Use a locally installed pwsh 7.7.1 executable exposed at pwsh/pwsh, with
writable cache, config and data directories alongside this folder. Then:

    python extract.py
    python run-fixture.py --out nominal-pool.json
    python run-close.py --out nominal-close.json
    python replacement-fixture.py

Exact original/rejected function snippets and aggregate results included.
Fixtures bind only owned synthetic loopback listeners and closed local ports.
No actual model or private logs included. Rejection is the deliverable.
