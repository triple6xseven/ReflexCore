# OW1 Oracle structural observation protocol

The [Studio grant](ORACLE-OBSERVATION-GRANT.md) and developer MCP share [one C# 5 codec](../tools/ReflexCore-OracleObservationProtocol.cs). See [operator steps](MCP.md#check-a-displayed-oracle-frame).

## Exact grammar

All fields are single-space-separated printable ASCII. There are no quoted strings, raw content, extensible command arguments, or whitespace normalization. Request has exactly 74 characters plus one LF (75 bytes); response has at most 192 ASCII bytes, terminated by closing the one-request connection, **no LF**. `<client>`, `<ticket>`, and `<observation>` are distinct nonzero lowercase 32-hex GUIDs (`N` format); client/ticket travel only within the local wire, never the public packet. Positive decimal integers are canonical invariant ASCII, no leading zero, sign, decimal point, grouping, exponents, or Unicode numbers.

```
OW1 <client> read <ticket><LF>
OW1 fresh_displayed <client> <ticket> <observation> <generation> <sequence> <width> <height> <age_ms> end
OW1 unavailable
```

The `<LF>` notation is one actual 0x0A byte, not literal characters. Only the verified, locally approved MCP connection supplies the client in the first line; a model tool cannot supply a connection ID, source, timestamp, verifier, operation, path, text or coordinates. The model's tool input is only the exact authorized ticket. `TryFormatRequest` formats the non-LF line; the local transport writes exactly one LF. `TryParseRequestFrame` accepts the complete byte frame and its actual received count, checks exact count, printable ASCII and terminal LF before allocation. Already strictly framed input may use `TryParseRequest` without LF. No `read -`, discovery, claim, grant renewal, other verbs, or automatic re-target.

`TryFormatReplyPayload` validates the typed observation and returns just the payload after `OW1 `, which the listener prepends. A valid success ends in the fixed literal `end` to prevent early EOF from shortening a variable-width numeric field (for example 650→65). Every proper prefix is invalid. Success must echo both exact expected connection and ticket; observation ID must not equal either. `generation` and `sequence` are positive and <= 2^53-1 (exact JSON integer); `width` 1..960, `height` 1..2160; `age_ms` 0..650. Geometry and actual frame identity were validated in the local grant, not proven by a peer's encoded dimensions. No source label, HWND/PID/creation time, raw QPC stamp, pixel, OCR metadata/text, UI target, model output, or error detail is serialized. Reject invalid producer metadata before encoding. `TryDecodeReplyFrame` checks actual received bytes and cap before ASCII conversion; `TryDecodeReply` parses only the exact success grammar, not partial or malformed data. A generic `OW1 unavailable` (including malformed/denied/expired/dropped read) carries no IDs or frame information and is not a correlating success receipt. All failures yield null decoded packet; the caller can emit `UnavailablePacket()` with only schema, status, execution_authority. No alternate action, retry or new grant follows from it.

## Freshness and privacy projection

Age at the producer was rounded up from the existing monotonic original displayed-frame timestamp by the local grant, not a heartbeat. The consumer must sample a trusted high-resolution `Stopwatch` immediately before emitting the request and immediately after receiving the complete response, including local transport identity checks. Same clock/frequency domain, nonnegative ordered tick values. The codec conservatively adds the ceiling of the **entire** exchange duration to the producer's rounded-up age. This deliberately overcounts pre-sampling elapsed time rather than understating freshness. It compares with the remaining 650ms budget before integer conversion, uses decimal to avoid overflow/round-down at extreme tick/frequency values, rejects unknown/reversed clocks or excess age, including 650ms plus one positive tick. This is a conservative age bound at the complete local response read, not a guarantee of later delivery freshness, latest frame or current real scene. Never cache or resend a previously sampled frame on a new request. The transport must discard deferred replies if it cannot establish freshness and local authorization at delivery. An independently revoked grant cannot undo data already delivered.

Public success is exactly the ten fields from the grant schema: `schema=reflexcore.oracle.observation.v1`, `status=fresh_displayed`, ephemeral non-authorizing `observation_id`, `generation`, `sequence`, `width`, `height`, `age_ms` (conservative), `freshness_limit_ms=650`, `execution_authority=false`. Correlation IDs and raw clock values stay private. A packet is never an action grant or evidence of application effect.

## Transport

The endpoint is `ReflexCore.Studio.OracleMetadata.<generation>` on a local current-user pipe. The launcher checks Studio's supervisor marker, executable, session, start time, pipe owner PID and MCP setting. Studio handles requests on its dispatcher only for the life of the approved grant. The launcher checks the marker and MCP setting again after reading the response. A competing client or changed identity cannot take over an existing ticket through the API. This protocol assumes a trusted local user account.

Studio links the same file that the PowerShell launcher pins through compilation. A changed or missing fourth source invalidates the [source comparison](CODEX-INTEGRATION.md).

## Portable qualification

`python -B tests/test_oracle_observation_protocol.py` uses a local .NET 8 SDK/reference pack and direct Roslyn with `/langversion:5` (the production codec needs only Framework-era APIs). It compiles the exact codec + inert fixture in a temporary directory, no restore, MSBuild, WPF, P/Invoke, capture, input, real pipe or model. Existing Python discovery includes the test; absent .NET8 is an explicit skip, so check exact hosted CI log for a PASS count, not just status. Tests cover exact/raw canonical frames, adversarial mutation of every field and byte position, number/culture bounds, rejection of every proper EOF prefix, request/response correlation, fixed generic refusal and public projection, producer validation, extreme monotonic timing, ceiling and boundary rejection. The Windows stdio and pipe fixture in `tasks/Test-PracticeBridge.ps1` separately exercises the exact launcher and Studio transport using inert metadata. A small packet alone does not establish a desktop speedup or a particular reduction in model usage.
