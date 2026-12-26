using System;
using System.IO;
using System.Net;
using System.Text;
using System.Threading;

namespace ReflexCore.Control
{
    // Both transports are read-only; HTTP can only query loopback residency.
    // Charge incoming bytes, not UTF-16 characters after an unbounded allocation.
    internal static class ModelMetadata
    {
        internal static string ReadUtf8(Stream input, long declared, int limit)
        {
            if (declared > limit) throw new InvalidDataException("Model metadata exceeded its byte limit.");
            var buffer = new byte[Math.Min(limit + 1, 8192)];
            using (var result = new MemoryStream())
            {
                while (true)
                {
                    int n = input.Read(buffer, 0, Math.Min(buffer.Length, limit + 1 - (int)result.Length));
                    if (n == 0) break;
                    if (n > limit - result.Length) throw new InvalidDataException("Model metadata exceeded its byte limit.");
                    result.Write(buffer, 0, n);
                }
                if (declared >= 0 && result.Length != declared) throw new EndOfStreamException();
                var bytes = result.GetBuffer();
                int start = result.Length >= 3 && bytes[0] == 239 && bytes[1] == 187 && bytes[2] == 191 ? 3 : 0;
                return new UTF8Encoding(false, true).GetString(bytes, start, (int)result.Length - start);
            }
        }

        internal static string ReadLease(string path)
        {
            try
            {
                using (var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read | FileShare.Delete))
                    return ReadUtf8(file, file.Length, 2048);
            }
            catch (FileNotFoundException) { return null; }
            catch (DirectoryNotFoundException) { return null; }
        }

        internal static string ReadResidency(int port)
        {
            const int deadline = 1800;
            var request = (HttpWebRequest)WebRequest.Create("http://127.0.0.1:" + port + "/api/ps");
            request.Proxy = null;
            request.AllowAutoRedirect = false;
            request.Timeout = request.ReadWriteTimeout = deadline;
            // A per-read timeout alone does not bound a slow, continuous body.
            using (var expiry = new CancellationTokenSource(deadline))
            using (expiry.Token.Register(request.Abort))
            using (var reply = (HttpWebResponse)request.GetResponse())
            {
                if (reply.StatusCode != HttpStatusCode.OK) throw new IOException("Model status unavailable.");
                using (expiry.Token.Register(reply.Close))
                using (var body = reply.GetResponseStream())
                {
                    string text = ReadUtf8(body, reply.ContentLength, 524288);
                    // Some transports convert an abort into an early EOF. It
                    // must not succeed merely because Content-Length is absent.
                    expiry.Token.ThrowIfCancellationRequested();
                    return text;
                }
            }
        }
    }
}
