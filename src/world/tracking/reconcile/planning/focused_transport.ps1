# Fixed child of the native Focused router. All inputs are bounded, typed packets.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$clock = [Diagnostics.Stopwatch]::StartNew()
$sent = $false
$status = 'unavailable'
$metadata = $null
$reply = $null
$requestMs = $null
$headerMs = $null
$responseBytes = 0
$client = $null
$handler = $null
$cancel = $null

function Read-Response($method, [string]$path, $content, [int]$limit) {
    $message = [Net.Http.HttpRequestMessage]::new($method, $script:base + $path)
    $response = $null
    $started = $clock.ElapsedMilliseconds
    try {
        if ($null -ne $content) {
            $message.Content = [Net.Http.StringContent]::new($content, [Text.Encoding]::UTF8, 'application/json')
            $script:sent = $true
        }
        $response = $client.SendAsync($message, [Net.Http.HttpCompletionOption]::ResponseHeadersRead, $cancel.Token).GetAwaiter().GetResult()
        if ($null -ne $content) { $script:headerMs = $clock.ElapsedMilliseconds - $started }
        if ([int]$response.StatusCode -ne 200) { throw 'provider_http_status' }
        if ($response.Content.Headers.ContentLength -gt $limit) { throw 'provider_oversize' }
        $stream = $response.Content.ReadAsStreamAsync().GetAwaiter().GetResult()
        $buffer = [byte[]]::new($limit + 1)
        $offset = 0
        do {
            $n = $stream.ReadAsync($buffer, $offset, $buffer.Length - $offset, $cancel.Token).GetAwaiter().GetResult()
            $offset += $n
            if ($offset -gt $limit) { throw 'provider_oversize' }
        } while ($n -gt 0)
        if ($null -ne $content) {
            $script:requestMs = $clock.ElapsedMilliseconds - $started
            $script:responseBytes = $offset
        }
        return [Text.UTF8Encoding]::new($false, $true).GetString($buffer, 0, $offset)
    } finally {
        if ($response) { $response.Dispose() }
        $message.Dispose()
    }
}

try {
    Add-Type -AssemblyName System.Net.Http
    $port = [int]$env:REFLEX_FOCUSED_PORT
    $ms = [int]$env:REFLEX_FOCUSED_TIMEOUT
    if (($port -lt 1 -or $port -gt 65535) -or $ms -le 0 -or $ms -gt 45000 -or $env:REFLEX_FOCUSED_PACKET.Length -gt 4096) { throw 'provider_packet' }
    $script:base = 'http://127.0.0.1:' + $port
    $packet = ConvertFrom-Json $env:REFLEX_FOCUSED_PACKET
    $handler = [Net.Http.HttpClientHandler]::new()
    $handler.UseProxy = $false
    $handler.AllowAutoRedirect = $false
    $handler.UseCookies = $false
    $client = [Net.Http.HttpClient]::new($handler, $false)
    $client.Timeout = [Threading.Timeout]::InfiniteTimeSpan
    $cancel = [Threading.CancellationTokenSource]::new([Math]::Max(1, $ms - [int]$clock.ElapsedMilliseconds))
    $catalog = Read-Response ([Net.Http.HttpMethod]::Get) '/api/tags' $null 32768 | ConvertFrom-Json
    $tag = @($catalog.models | Where-Object { $_.name -ceq $packet.model })
    if ($tag.Count -ne 1 -or $tag[0].digest -cnotmatch '^[0-9a-f]{64}$' -or
        $tag[0].details.format -cne 'gguf' -or $tag[0].remote_model -or $tag[0].remote_host -or
        ($null -ne $tag[0].capabilities -and $tag[0].capabilities -cnotcontains 'completion')) {
        $status = 'model_not_local'
    } else {
        $quant = $tag[0].details.quantization_level
        if ($quant -cnotmatch '^[A-Za-z0-9_]{1,24}$') { $quant = $null }
        $metadata = [ordered]@{ digest = $tag[0].digest; quantization = $quant }
        $required = $env:REFLEX_FOCUSED_RESIDENT_DIGEST
        if ($required) {
            $loaded = Read-Response ([Net.Http.HttpMethod]::Get) '/api/ps' $null 32768 | ConvertFrom-Json
            $resident = @($loaded.models | Where-Object { $_ })
            $expires = [DateTimeOffset]::MinValue
            $leaseKnown = [DateTimeOffset]::TryParse([string]$resident[0].expires_at, [ref]$expires)
            if ($tag[0].digest -cne $required -or $resident.Count -ne 1 -or
                $resident[0].name -cne $packet.model -or $resident[0].digest -cne $required -or
                $resident[0].size_vram -le 0 -or $resident[0].context_length -lt 1024 -or
                $resident[0].context_length -gt 2048 -or !$leaseKnown -or
                $expires -le [DateTimeOffset]::Now.AddMilliseconds($ms - $clock.ElapsedMilliseconds)) {
                $status = 'residency_required'
            } else {
                $metadata.resident_vram_bytes = [uint64]$resident[0].size_vram
                $metadata.resident_context_tokens = [uint64]$resident[0].context_length
            }
        }
        if ($status -cne 'residency_required') {
            $reply = Read-Response ([Net.Http.HttpMethod]::Post) '/api/generate' $env:REFLEX_FOCUSED_PACKET 8192
            $status = 'ok'
        }
    }
} catch {
    if ($cancel -and $cancel.IsCancellationRequested) { $status = 'timeout' }
    elseif ($_.Exception.Message -ceq 'provider_oversize') { $status = 'oversize' }
} finally {
    if ($cancel) { $cancel.Dispose() }
    if ($client) { $client.Dispose() }
    if ($handler) { $handler.Dispose() }
}
[Console]::WriteLine((ConvertTo-Json -Depth 5 -Compress -InputObject ([ordered]@{
    status=$status; sent=$sent; metadata=$metadata; reply=$reply; request_ms=$requestMs
    header_ms=$headerMs; response_bytes=$responseBytes
})))
