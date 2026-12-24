function Api([string]$method,[string]$path,[object]$body=$null,[int]$seconds=30,$admission=$null){
 Add-Type -AssemblyName System.Net.Http
 $handler=New-Object System.Net.Http.HttpClientHandler
 $handler.UseProxy=$false
 $handler.AllowAutoRedirect=$false
 $client=[System.Net.Http.HttpClient]::new($handler)
 $client.Timeout=[TimeSpan]::FromSeconds($seconds)
 $client.MaxResponseContentBufferSize=if($admission){32768}else{524288}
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
 }finally{if($response){$response.Dispose()};$client.Dispose();$handler.Dispose()}
}
