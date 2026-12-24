# Read-only inventory requests have an invocation-local connection pool.
# Keep mutating/admitted requests on their own original client and lifecycle.
$modelReadClient=$null
function Get-ModelReadClient {
 if($null -eq $script:modelReadClient){
  Add-Type -AssemblyName System.Net.Http
  $handler=New-Object System.Net.Http.HttpClientHandler
  $client=$null
  try{
   $handler.UseProxy=$false
   $handler.AllowAutoRedirect=$false
   # Old per-request clients carry no cookie state into the next GET.
   $handler.UseCookies=$false
   $client=[System.Net.Http.HttpClient]::new($handler)
   $client.Timeout=[Threading.Timeout]::InfiniteTimeSpan
   $client.MaxResponseContentBufferSize=524288
   $script:modelReadClient=$client
  }catch{
   if($client){$client.Dispose()}else{$handler.Dispose()}
   throw
  }
 }
 return $script:modelReadClient
}
function Api([string]$method,[string]$path,[object]$body=$null,[int]$seconds=30,$admission=$null){
 $pooled=$method -eq 'GET' -and !$admission -and $seconds -gt 0 -and $seconds -le 2147483 -and ($path -ceq '/api/tags' -or $path -ceq '/api/ps')
 $handler=$null
 $deadline=$null
 if($pooled){
  $client=Get-ModelReadClient
  $deadline=[Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds($seconds))
 }else{
  Add-Type -AssemblyName System.Net.Http
  $handler=New-Object System.Net.Http.HttpClientHandler
  $handler.UseProxy=$false
  $handler.AllowAutoRedirect=$false
  $client=[System.Net.Http.HttpClient]::new($handler)
  $client.Timeout=[TimeSpan]::FromSeconds($seconds)
  $client.MaxResponseContentBufferSize=if($admission){32768}else{524288}
 }
 $response=$null
 try{
  $uri=$api+$path
  if($pooled){$response=$client.GetAsync($uri,$deadline.Token).GetAwaiter().GetResult()}
  elseif($method -eq 'GET'){$response=$client.GetAsync($uri).GetAwaiter().GetResult()}
  else{
   $json=ConvertTo-Json -InputObject $body -Depth 8 -Compress
   $content=[System.Net.Http.StringContent]::new($json,[Text.Encoding]::UTF8,'application/json')
   try{$response=$client.PostAsync($uri,$content).GetAwaiter().GetResult()}finally{$content.Dispose()}
  }
  if(-not $response.IsSuccessStatusCode){throw ('Ollama HTTP '+[int]$response.StatusCode)}
  if($admission){
   if([int]$response.StatusCode -ne 200){throw 'Provider completion unavailable.'}
   $raw=$response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult()
   Write-ConsoleCompletion $admission $raw
  }
  $s=$response.Content.ReadAsStringAsync().GetAwaiter().GetResult()
  if($s.Length -gt 524288){throw 'Ollama metadata response exceeded limit'}
  $parsed=$s | ConvertFrom-Json -ErrorAction Stop
  return $parsed
 }finally{
  if($response){$response.Dispose()}
  if($deadline){$deadline.Dispose()}
  if(!$pooled){$client.Dispose();$handler.Dispose()}
 }
}
