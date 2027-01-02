using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Media.Imaging;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    // An explicit search talks only to Openverse. The existing Media Hunter
    // worker downloads originals after selection, never an address from a prompt.
    sealed class ReplayPhoto
    {
        const string Images = "https://api.openverse.org/v1/images/";
        static readonly Lazy<HttpClient> Client = new(() =>
        {
            var http = new HttpClient(new HttpClientHandler
            {
                AllowAutoRedirect = false, UseCookies = false, UseProxy = false,
                AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate
            }) { Timeout = TimeSpan.FromSeconds(15), MaxResponseContentBufferSize = 512 * 1024 };
            http.DefaultRequestHeaders.UserAgent.ParseAdd("ReflexCore/0.7 (https://github.com/triple6xseven/ReflexCore)");
            return http;
        });

        internal readonly Guid Id;
        internal readonly string Url;
        internal readonly int Width, Height;
        internal BitmapSource Image { get; private set; }
        internal string Output(string folder) => Path.Combine(folder, $"Openverse-{Id:N}.jpg");

        ReplayPhoto(Guid id, string url, int width, int height)
        {
            Id = id;
            Url = url;
            Width = width;
            Height = height;
        }

        static async Task<byte[]> Fetch(string url, string type, CancellationToken stop)
        {
            using var reply = await Client.Value.GetAsync(url, stop).ConfigureAwait(false);
            if (reply.StatusCode != HttpStatusCode.OK || reply.Content.Headers.ContentType?.MediaType != type)
                throw new InvalidDataException();
            return await reply.Content.ReadAsByteArrayAsync().ConfigureAwait(false);
        }

        internal static ReplayPhoto[] ReadResults(string json)
        {
            var parser = new JavaScriptSerializer { MaxJsonLength = 512 * 1024, RecursionLimit = 12 };
            if (parser.DeserializeObject(json) is not Dictionary<string, object> response ||
                !response.TryGetValue("results", out var items) || items is not object[] rows || rows.Length > 20)
                throw new InvalidDataException();
            var photos = new List<ReplayPhoto>();
            foreach (var row in rows.OfType<Dictionary<string, object>>())
            {
                object Get(string key) => row.TryGetValue(key, out var value) ? value : null;
                if (Get("license") is not "cc0" || Get("source") is not "flickr" ||
                    Get("license_url") is not "https://creativecommons.org/publicdomain/zero/1.0/" ||
                    Get("category") is not "photograph" || Get("filetype") is not "jpg" ||
                    Get("mature") is not false || Get("unstable__sensitivity") is not object[] sensitivity ||
                    sensitivity.Length != 0 || !Guid.TryParseExact(Get("id") as string, "D", out var id) ||
                    id == Guid.Empty || Get("width") is not int width || Get("height") is not int height ||
                    !MediaDimensions(width, height) || Get("url") is not string url || url.Length > 140 ||
                    !Regex.IsMatch(url, @"\Ahttps://live\.staticflickr\.com/[0-9]{1,9}/[0-9]{1,20}_[0-9a-f]{8,32}_[a-z]\.jpg\z") ||
                    photos.Any(p => p.Id == id || p.Url == url)) continue;
                photos.Add(new(id, url, width, height));
                if (photos.Count == 3) break;
            }
            return photos.ToArray();
        }

        async Task Preview(CancellationToken stop)
        {
            try
            {
                var bytes = await Fetch($"{Images}{Id:D}/thumb/", "image/jpeg", stop).ConfigureAwait(false);
                stop.ThrowIfCancellationRequested();
                using var buffer = new MemoryStream(bytes, false);
                var decoder = new JpegBitmapDecoder(buffer, BitmapCreateOptions.IgnoreColorProfile,
                    BitmapCacheOption.None);
                if (decoder.Frames.Count != 1 || decoder.Frames[0].PixelWidth is < 1 or > 2048 ||
                    decoder.Frames[0].PixelHeight is < 1 or > 2048) return;
                buffer.Position = 0;
                var image = new BitmapImage();
                image.BeginInit();
                image.CreateOptions = BitmapCreateOptions.IgnoreColorProfile;
                image.CacheOption = BitmapCacheOption.OnLoad;
                image.StreamSource = buffer;
                image.DecodePixelWidth = Math.Min(240, decoder.Frames[0].PixelWidth);
                image.EndInit();
                image.Freeze();
                Image = image;
            }
            catch (Exception ex) when (ex is HttpRequestException or TaskCanceledException or
                IOException or InvalidDataException or FormatException or NotSupportedException or ArgumentException)
            { stop.ThrowIfCancellationRequested(); }
        }

        internal static async Task<ReplayPhoto[]> Search(string query, CancellationToken stop)
        {
            var url = Images + "?q=" + Uri.EscapeDataString(query) +
                "&license=cc0&category=photograph&source=flickr&page_size=20";
            var bytes = await Fetch(url, "application/json", stop).ConfigureAwait(false);
            var results = ReadResults(new UTF8Encoding(false, true).GetString(bytes));
            await Task.WhenAll(results.Select(p => p.Preview(stop))).ConfigureAwait(false);
            stop.ThrowIfCancellationRequested();
            return results.Where(p => p.Image != null).ToArray();
        }
    }
}
