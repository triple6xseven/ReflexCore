using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed class ShelfException : Exception
    {
        public ShelfException(string message) : base(message) { }
    }

    sealed class ShelfItem
    {
        public string Id, Path, Kind;
        public long Bytes, Observed, Expires;
    }

    sealed class ShelfCollection
    {
        public string Id, Name;
        public ShelfItem[] Items;
    }

    // One scoped native request. Receiving an inventory does not verify the
    // listed files. Check the exact item and revision just before using it.
    sealed class ShelfInventory
    {
        const int Limit = 1024 * 1024;
        public long Revision;
        public ShelfCollection[] Collections;

        static long Number(Dictionary<string, object> row, string key)
        {
            if (row.TryGetValue(key, out var value))
            {
                if (value is int small && small >= 0) return small;
                if (value is long large && large >= 0) return large;
            }
            throw new InvalidDataException();
        }

        static string Text(Dictionary<string, object> row, string key)
        {
            if (!row.TryGetValue(key, out var value) || value is not string text ||
                string.IsNullOrWhiteSpace(text) || text.Any(char.IsControl)) throw new InvalidDataException();
            return text;
        }

        static string UniqueId(Dictionary<string, object> row, HashSet<string> ids)
        {
            string id = Text(row, "id");
            if (!Regex.IsMatch(id, @"\A[a-f0-9]{32}\z") || !ids.Add(id)) throw new InvalidDataException();
            return id;
        }

        static ShelfInventory Parse(object value, string action, string id, string item, long revision)
        {
            if (value is not Dictionary<string, object> reply || reply.Count != 3 ||
                !reply.TryGetValue("collections", out var rows) || rows is not object[] groups || groups.Length > 16)
                throw new InvalidDataException();
            string status = Text(reply, "status");
            if (status != "ok")
                throw new ShelfException(status switch
                {
                    "conflict" => "Shelf changed. Refresh and check the collection before trying again.",
                    "busy" => "Another Shelf update is running. Refresh in a moment.",
                    "limit" => "Shelf limit reached. Use fewer files or remove old references. Each file must be at most 64 MiB.",
                    "missing" => "This item or collection may have expired. Refresh Shelf.",
                    "invalid" when action == "create" => "Choose a unique collection name, up to 48 characters.",
                    "invalid" => "Check for duplicate files and unsupported names.",
                    _ when action == "check" => "Could not verify this file. It may have changed, moved or expired.",
                    _ when action == "import" => "Could not verify all saved results. Check the original Batch list and refresh Shelf.",
                    _ => "Shelf could not confirm the change. Refresh and check access to the selected local files."
                });
            var result = new ShelfInventory { Revision = Number(reply, "revision"), Collections = new ShelfCollection[groups.Length] };
            var ids = new HashSet<string>(StringComparer.Ordinal);
            for (int i = 0; i < groups.Length; i++)
            {
                if (groups[i] is not Dictionary<string, object> group || group.Count != 3 ||
                    !group.TryGetValue("items", out var list) || list is not object[] items || items.Length > 32)
                    throw new InvalidDataException();
                var collection = new ShelfCollection { Id = UniqueId(group, ids), Name = Text(group, "name"), Items = new ShelfItem[items.Length] };
                if (collection.Name.Length > 96) throw new InvalidDataException();
                result.Collections[i] = collection;
                for (int j = 0; j < items.Length; j++)
                {
                    if (items[j] is not Dictionary<string, object> row || row.Count != 6) throw new InvalidDataException();
                    var entry = new ShelfItem
                    {
                        Id = UniqueId(row, ids), Kind = Text(row, "kind"), Path = Text(row, "path"),
                        Bytes = Number(row, "bytes"), Observed = Number(row, "observed_utc_ms"),
                        Expires = Number(row, "expires_utc_ms")
                    };
                    if (entry.Kind is not ("file" or "batch_png") || entry.Path.Length > 1024 ||
                        !Regex.IsMatch(entry.Path, @"\A[A-Za-z]:\\[^:]+$") || entry.Bytes > 64L * 1024 * 1024 ||
                        entry.Observed <= 0 || entry.Expires <= entry.Observed ||
                        entry.Expires - entry.Observed > 86400000 || entry.Expires > 253402300799999)
                        throw new InvalidDataException();
                    collection.Items[j] = entry;
                }
            }
            if (action == "check")
            {
                var selected = result.Collections.SingleOrDefault(g => g.Id == id)?.Items.SingleOrDefault(x => x.Id == item);
                if (selected == null || result.Revision != revision ||
                    selected.Expires <= BrowserUtcNow().ToUnixTimeMilliseconds()) throw new InvalidDataException();
            }
            else if (action != "list" && result.Revision <= revision) throw new InvalidDataException();
            return result;
        }

        public static async Task<ShelfInventory> Request(string root, string action, long revision,
            string id, string item, string name, string[] paths, CancellationToken token)
        {
            try
            {
                var payload = new Dictionary<string, object> { ["action"] = action };
                if (action != "list") payload.Add("revision", revision);
                if (action is not ("list" or "create")) payload.Add("id", id);
                switch (action)
                {
                    case "list": case "drop": break;
                    case "create": payload.Add("name", name); break;
                    case "check": case "remove": payload.Add("item", item); break;
                    case "add":
                        if (paths == null || paths.Length is < 1 or > 16)
                            throw new ShelfException("Drop 1 to 16 local files at a time.");
                        payload.Add("paths", paths);
                        break;
                    case "import":
                        var saved = await Task.Run(BatchShelf.Load, token).ConfigureAwait(false);
                        if (saved == null) throw new ShelfException("No saved Batch results. Enable Shelf in Reflex Batch before converting.");
                        payload.Add("run", saved.Run);
                        payload.Add("references", saved.References);
                        break;
                    default: throw new InvalidDataException();
                }
                payload.Add("owner", await Task.Run(BatchShelf.InventoryOwner, token).ConfigureAwait(false));
                var codec = new JavaScriptSerializer { MaxJsonLength = Limit, RecursionLimit = 8 };
                var wire = new UTF8Encoding(false, true).GetBytes(codec.Serialize(payload) + "\n");
                if (wire.Length > 256 * 1024) throw new InvalidDataException();
                var result = await MediaReply(root, "shelf-inventory", wire, Limit, 45000, token).ConfigureAwait(false);
                token.ThrowIfCancellationRequested();
                return Parse(codec.DeserializeObject(result), action, id, item, revision);
            }
            catch (Exception error) when (BrowserCheckError(error) || error is OverflowException or FormatException)
            {
                token.ThrowIfCancellationRequested();
                throw new ShelfException("No confirmed Shelf result. Refresh before retrying. Check local settings and disk access.");
            }
        }
    }
}
