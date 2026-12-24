# Reuse only the Watch status client's managed setup, NOT its TCP connection.
# Each authoritative observation must reach the current loopback listener,
# rather than a socket accepted by a prior provider instance.
$modelStatusClient=$null
function Get-ModelStatusClient {
 if($null -eq $script:modelStatusClient){
  Add-Type -AssemblyName System.Net.Http
  $handler=New-Object System.Net.Http.HttpClientHandler
  $client=$null
  try{
   $handler.UseProxy=$false
   $handler.AllowAutoRedirect=$false
   $handler.UseCookies=$false
   $client=[System.Net.Http.HttpClient]::new($handler)
   $client.Timeout=[TimeSpan]::FromSeconds(5)
   $client.MaxResponseContentBufferSize=524288
   $client.DefaultRequestHeaders.ConnectionClose=$true
   $script:modelStatusClient=$client
  }catch{
   if($client){$client.Dispose()}else{$handler.Dispose()}
   throw
  }
 }
 return $script:modelStatusClient
}
function Api([string]$method,[string]$path,[object]$body=$null,[int]$seconds=30,$admission=$null){
 $reuse=$script:Action -eq 'Watch' -and $method -eq 'GET' -and !$admission -and $seconds -eq 5 -and $path -ceq '/api/ps'
 $handler=$null
 if($reuse){
  $client=Get-ModelStatusClient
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
  if($method -eq 'GET'){$response=$client.GetAsync($uri).GetAwaiter().GetResult()}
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
  if(!$reuse){$client.Dispose();$handler.Dispose()}
 }
}
