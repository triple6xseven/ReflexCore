using System;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;

namespace ReflexCore.Studio;

internal enum ReplayIntent { Find, Copy, Move, Measure, Photos, RedditDraft }

// Parsing describes a preview. Neither a request nor a previous success can
// authorize a write. Unrecognized phrases fall through to Studio's task router.
internal sealed class ReplayRequest
{
    internal const string Everywhere = "All local drives";
    const string Place = @"(?:desktop|downloads|documents|pictures|temp|all local drives|everywhere|загруз(?:ки|ках|ок)|рабоч(?:ий стол|ем столе|его стола)|документах|документы|документов|изображения|везде|""[a-z]:\\[^""\r\n]*"")";
    const string Pattern = @"\A(?<verb>find|collect|copy|move|найди|собери|скопируй|скопировать|перемести|перенеси|переместить)" +
        @"(?: (?:me|мне))?(?: (?<here>сюда|here))?(?: (?:all|все))?(?: (?:файлы|files))? (?<explicit>\*?\.|формата )?(?<ext>[a-z0-9]{1,12})(?: (?:files|файлы))?" +
        @"(?:,? (?:которые найд[её]шь|that you find))?(?: (?:(?:from|in|из|на|в) )?(?<from>" + Place +
        @"))?(?: (?:to|into|в|на) (?<to>" + Place + @")| (?<here>сюда|here))?\z";
    static readonly Regex Files = new(Pattern, RegexOptions.IgnoreCase | RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(100));
    const RegexOptions Options = RegexOptions.IgnoreCase | RegexOptions.CultureInvariant;
    const string Rank = @"(?<rank>newest|latest|largest|сам(?:ый|ую|ые) (?:новый|новую|новые|свежий|свежую|свежие|большой|большую|большие|крупный|крупную|крупные)|(?:самых )?(?:новых|свежих|больших|крупных)|последн(?:ий|юю|ие|их))";
    const string Quantity = @"(?<count>" + ReplaySelection.Quantity + ")";
    static readonly Regex Ordered = new(@"\A(?:(?<find>find|найди)|copy|скопируй|скопировать)(?: me| мне| the)? (?:" +
        Quantity + " " + Rank + "|" + Rank + "(?: " + Quantity + @")?)(?: файл(?:а|ов)?| files?)? (?<rest>.+)\z", Options, TimeSpan.FromMilliseconds(100));
    static readonly Regex EachFolder = new(@"\A(?:(?<ext>\*?\.[a-z0-9]{1,12}) )?" +
        @"(?:per folder|in each folder|из каждой папки|в каждой папке|по папкам)(?: (?<tail>.+))?\z", Options, TimeSpan.FromMilliseconds(100));
    static readonly Regex Follow = new(@"\A(?:(?:теперь|now) )?(?:(?<copy>скопируй|copy)|перемести|перенеси|move) (?:их|именно их|them|these)" +
        @"(?: (?:to|into|в|на) (?<to>" + Place + @")| (?:сюда|here))\z", Options, TimeSpan.FromMilliseconds(100));
    static readonly Regex ChangeFolder = new(@"\A(?:same|again|now|теперь|так же|повтори) " +
        @"(?:(?<source>from|из)|to|into|в|на) (?<path>" + Place + @")\z", Options, TimeSpan.FromMilliseconds(100));
    static readonly Regex Measure = new(@"\A(?:(?:how much space does|check|measure|проверь|оцени|проанализируй|сколько занимает|сколько места занимает|проанализируй сколько (?:места )?занимает) )?(?:сейчас )?(?<kind>temp|temporary files|temp folder|shader cache|directx shader cache|временные файлы|папку temp|к[эе]ш temp|к[эе]ш шейдеров(?: directx)?|к[эе]ш directx)(?: size| take| windows)?(?: и (?:по|о)?чисти(?: его)?| and clean it)?[?]?\z",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant, TimeSpan.FromMilliseconds(100));
    const string Term = @"(?<q>[\p{L}0-9][\p{L}\p{M} 0-9-]{0,62}?)";
    static readonly Regex Photos = new(@"\A(?:find|search for|download|найди|поищи|скачай)(?: (?:me|мне))? " +
        @"(?:(?:photos? of|pictures? of|фото|фотографии|фотки) " + Term + "|" + Term + @" (?:photos?|pictures?))" +
        @"(?:,? (?:(?:и (?:скачай|сохрани)(?: их)?(?: мне)? )?на рабочий стол|(?:and (?:save|download)(?: them)? )?to (?:my )?desktop))?\z",
        Options, TimeSpan.FromMilliseconds(100));
    static readonly Regex Draft = new(@"\A(?:draft (?:on |for )?reddit|write on reddit|напиши (?:на |в )(?:reddit|реддит[е]?)|черновик (?:для )?(?:reddit|реддита))\s*[:—]?[ \t]+(?<title>[^\p{C}]{1,180})\z",
        Options, TimeSpan.FromMilliseconds(100));

    [DllImport("shell32.dll")]
    static extern int SHGetKnownFolderPath([MarshalAs(UnmanagedType.LPStruct)] Guid id, uint flags, IntPtr user, out IntPtr path);

    internal static string Downloads
    {
        get
        {
            if (SHGetKnownFolderPath(new Guid("374DE290-123F-4565-9164-39C4925E467B"), 0x4000, IntPtr.Zero, out var p) != 0)
                return "";
            try { return Marshal.PtrToStringUni(p) ?? ""; }
            finally { Marshal.FreeCoTaskMem(p); }
        }
    }

    internal static string Desktop => Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
    internal static string Shaders => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "D3DSCache");

    internal static string Resolve(string s) => s.ToLowerInvariant() switch
    {
        "" => "",
        "desktop" or "рабочий стол" or "рабочем столе" or "рабочего стола" => Desktop,
        "downloads" or "загрузки" or "загрузках" or "загрузок" => Downloads,
        "pictures" or "изображения" => Environment.GetFolderPath(Environment.SpecialFolder.MyPictures),
        "documents" or "документах" or "документы" or "документов" => Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),
        "everywhere" or "all local drives" or "везде" => Everywhere,
        "temp" => Path.GetTempPath(),
        _ => s.Trim('"')
    };

    internal ReplayIntent Intent { get; }
    internal string Extension { get; }
    internal string Source { get; }
    internal string Destination { get; }
    internal string Query { get; }
    internal bool FromSearch { get; private set; }
    internal bool Writes => Intent == ReplayIntent.Copy || Intent == ReplayIntent.Move;
    internal string RequiredColumns { get; private set; }
    internal ReplaySelection Selection { get; private set; }

    internal ReplayRequest WithFolders(string source, string destination) =>
        new(Intent, Extension, source, destination, Query) { RequiredColumns = RequiredColumns, Selection = Selection };

    internal ReplayRequest Select(ReplaySelection selection)
    {
        if (Intent is not (ReplayIntent.Copy or ReplayIntent.Find) || Selection != null || selection == null)
            throw new InvalidDataException();
        var result = WithFolders(Source, Destination);
        result.FromSearch = FromSearch;
        result.Selection = selection;
        return result;
    }

    internal ReplayRequest RequireColumns(string columns)
    {
        if (Intent != ReplayIntent.Copy || Extension is not (".csv" or ".tsv") ||
            RequiredColumns != null && RequiredColumns != columns)
            throw new InvalidDataException();
        ReplayColumnRule.ParseColumns(columns);
        var result = WithFolders(Source, Destination);
        result.RequiredColumns = columns;
        result.FromSearch = FromSearch;
        return result;
    }

    internal ReplayRequest(ReplayIntent intent, string extension, string source, string destination = "", string query = "")
    {
        Intent = intent;
        Extension = extension;
        Source = source;
        Destination = destination;
        Query = query;
    }

    internal static bool RefersToResults(string text) =>
        text is { Length: <= 720 } && Follow.IsMatch(text.Trim());

    internal static ReplayRequest Parse(string text, ReplayRequest prior = null)
    {
        if (string.IsNullOrWhiteSpace(text) || text.Length > 720) return null;
        text = text.Trim();
        var ordered = Ordered.Match(text);
        if (!ordered.Success) return ParseCore(text, prior);
        var g = ordered.Groups;
        string rank = g["rank"].Value.ToLowerInvariant();
        int count = g["count"].Success ? int.Parse(g["count"].Value, CultureInfo.InvariantCulture) : 1;
        bool largest = rank == "largest" || rank.Contains("больш") || rank.Contains("крупн");
        string rest = g["rest"].Value;
        var each = EachFolder.Match(rest);
        if (each.Success)
        {
            if (g["count"].Success) return null;
            rest = (each.Groups["ext"].Value + " " + each.Groups["tail"].Value).Trim();
        }
        var selection = new ReplaySelection(largest ? "largest" : "newest", count, each.Success);
        if (g["find"].Success)
        {
            var search = ParseCore("find " + rest, null);
            return search?.Intent == ReplayIntent.Find ? search.Select(selection) : null;
        }
        if (Regex.IsMatch(rest, @"\A(?:из них |of them |to |into |на |в |сюда\z|here\z)", Options))
            rest = "them " + Regex.Replace(rest, @"\A(?:из них |of them )", "", Options);
        var copy = ParseCore("copy " + rest, prior);
        if (copy?.Intent != ReplayIntent.Copy) return null;
        if (copy.Selection == null) return copy.Select(selection);
        // A refinement must also mean the same thing on Repeat and in a
        // saved task. A second ordering would require two separate limits.
        if (copy.Selection.Newest != selection.Newest || copy.Selection.PerFolder != selection.PerFolder ||
            count > copy.Selection.Count) return null;
        copy.Selection = selection;
        return copy;
    }

    static ReplayRequest ParseCore(string text, ReplayRequest prior)
    {
        if (prior != null && (prior.Writes || prior.Intent == ReplayIntent.Find))
        {
            var follow = Follow.Match(text);
            if (prior.Intent == ReplayIntent.Find && follow.Success)
            {
                string destination = Resolve(follow.Groups["to"].Value);
                bool copy = follow.Groups["copy"].Success;
                if (destination == Everywhere || !copy && prior.Selection != null) return null;
                return new(copy ? ReplayIntent.Copy : ReplayIntent.Move, prior.Extension, prior.Source, destination)
                    { FromSearch = true, Selection = prior.Selection };
            }
            var again = Regex.Match(text, @"\A(?:same for|again for|так же для|теперь для|повтори для) \.?([a-z0-9]{1,12})\z",
                RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);
            if (again.Success)
            {
                string extension = "." + again.Groups[1].Value.ToLowerInvariant();
                if (prior.RequiredColumns != null && extension is not (".csv" or ".tsv")) return null;
                return new(prior.Intent, extension, prior.Source, prior.Destination)
                    { Selection = prior.Selection, RequiredColumns = prior.RequiredColumns };
            }
            // A new folder means a fresh scan. "Copy them" above is the only
            // refinement that binds a copy to an existing search result.
            var change = ChangeFolder.Match(text);
            if (change.Success && prior.Intent is ReplayIntent.Copy or ReplayIntent.Find)
            {
                var path = Resolve(change.Groups["path"].Value);
                if (path.Length == 0) return null;
                if (change.Groups["source"].Success) return prior.WithFolders(path, prior.Destination);
                if (prior.Intent == ReplayIntent.Copy && path != Everywhere)
                    return prior.WithFolders(prior.Source, path);
                return null;
            }
        }
        var photo = Photos.Match(text);
        if (photo.Success)
        {
            string term = photo.Groups["q"].Value.Trim().ToLowerInvariant();
            if (Regex.IsMatch(term, @"\b(?:и|затем|сохрани|скачай|на рабочий стол|and|then|save|download|to desktop)\b"))
                return null;
            string query = term switch
            {
                "котики" or "котиков" or "котов" or "кота" or "кошек" or "кошки" or "cats" => "cat",
                "котят" or "котёнка" or "котенка" or "kittens" => "kitten",
                "собак" or "собачек" or "собаки" or "dogs" => "dog",
                "гор" => "mountains",
                "заката" or "закатов" => "sunset",
                _ => term
            };
            return new(ReplayIntent.Photos, "", "", Desktop, query);
        }
        var draft = Draft.Match(text);
        if (draft.Success && draft.Groups["title"].Value.Trim().Length != 0)
            return new(ReplayIntent.RedditDraft, "", "", query: draft.Groups["title"].Value.Trim());
        var size = Measure.Match(text);
        if (size.Success)
        {
            var name = size.Groups["kind"].Value.ToLowerInvariant();
            return new(ReplayIntent.Measure, "", name.Contains("shader") || name.Contains("шейдер") ||
                name.Contains("directx") ? Shaders : Path.GetTempPath());
        }
        var file = Files.Match(text);
        if (!file.Success) return null;
        var verb = file.Groups["verb"].Value.ToLowerInvariant();
        var kind = verb switch
        {
            "find" or "найди" => ReplayIntent.Find,
            "move" or "перемести" or "перенеси" or "переместить" => ReplayIntent.Move,
            _ => ReplayIntent.Copy
        };
        var e = file.Groups["ext"].Value.ToLowerInvariant();
        // Keep ordinary queries like "find README" and "find largest files"
        // with the indexed-search handler unless the user names a file type.
        if (!file.Groups["explicit"].Success && !Regex.IsMatch(e, @"\A(ipa|apk|exe|pdf|docx?|xlsx?|pptx?|csv|tsv|md|txt|log|zip|7z|rar|json|jpg|jpeg|png|heic|gif|webp|wav|mp3|mov|mp4|mkv|psd|blend|obj|stl)\z"))
            return null;
        var from = file.Groups["from"];
        var to = file.Groups["to"];
        var here = file.Groups["here"];
        if (here.Success && (kind == ReplayIntent.Find || to.Success || here.Captures.Count != 1)) return null;
        string src = Resolve(from.Value), dst = Resolve(to.Value);
        if (kind != ReplayIntent.Find && !here.Success && !to.Success && from.Success &&
            Regex.IsMatch(text.Substring(0, from.Index), @" (?:to|into|в|на) \z", RegexOptions.CultureInvariant | RegexOptions.IgnoreCase))
            (src, dst) = ("", src);
        if (kind == ReplayIntent.Find && to.Success || dst == Everywhere) return null;
        return new(kind, "." + e, src, dst);
    }
}
