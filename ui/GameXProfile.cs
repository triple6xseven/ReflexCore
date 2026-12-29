using ReflexCore.Vision;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;

namespace ReflexCore.Studio;

// The optional profile lives outside the repository and public packages. Its
// identity is part of this build. Never start a script named by a task or model.
internal static class GameXProfile
{
    internal const string Digest = "1353D8C706A9224AE4488E1484B8791F52118CCA03C99EEE7B6A83D1B5A131FA";
    // P-256 public verifier for the v3 lab profile. Studio cannot sign updates.
    const string Verifier = "RUNTMSAAAAC94w2P+1zrJ2v1v7CaGU7hPKSAemhbBTbiPdyG/JMv+fMv3or65FiokDuej/D4jC/bR39GLhNC+h+nuHtNUcfc";
    static readonly string Folder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "ReflexCore", "labs", "game-x");
    static readonly string Program = Path.Combine(Folder, "Control-03.ps1");
    internal static bool Present => File.Exists(Program);

    static string Hash(Stream stream)
    {
        using var sha = SHA256.Create();
        return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
    }

    static (string Path, string Digest) VerifyUpdate(string manifest)
    {
        var m = Regex.Match(manifest, @"\AGX1 3 ([0-9]{4}) ([A-F0-9]{64}) ([A-Za-z0-9+/]{86}==)\z");
        if (!m.Success || m.Groups[1].Value == "0000") throw new InvalidDataException();
        string version = m.Groups[1].Value, digest = m.Groups[2].Value;
        var data = Encoding.ASCII.GetBytes("ReflexCore Game X\nGX1 3 " + version + " " + digest);
        try
        {
            using var pub = CngKey.Import(Convert.FromBase64String(Verifier), CngKeyBlobFormat.EccPublicBlob);
            using var signer = new ECDsaCng(pub) { HashAlgorithm = CngAlgorithm.Sha256 };
            byte[] signature = Convert.FromBase64String(m.Groups[3].Value);
            if (Convert.ToBase64String(signature) != m.Groups[3].Value || !signer.VerifyData(data, signature))
                throw new InvalidDataException();
        }
        catch (CryptographicException ex) { throw new InvalidDataException("Profile verification failed.", ex); }
        return (Path.Combine(Folder, "Control-03-" + version + ".ps1"), digest);
    }

    static (string Path, string Digest) Resolve()
    {
        // The optional selector carries a revision and a signed digest, never
        // a path. Missing is the base revision. Malformed stays unavailable.
        string path = Path.Combine(Folder, "Update-03.gx");
        try
        {
            if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
            using var input = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            if (input.Length != 164) throw new InvalidDataException();
            using var reader = new StreamReader(input, Encoding.ASCII, false);
            return VerifyUpdate(reader.ReadToEnd());
        }
        catch (FileNotFoundException) { return (Program, Digest); }
    }

    // Keep capabilities on the verified handle. Scan and Run can observe
    // different selections if a controller is updated between the two.
    sealed class ProfileFile : FileStream
    {
        internal bool GuestTouch, Training;
        internal ProfileFile(string path) : base(path, FileMode.Open, FileAccess.Read, FileShare.Read) { }
    }

    static ProfileFile Open(out string process, out string binary, out string[] exercises, out string profile, out bool villages, out bool openField, out bool campaign, out bool assaultMode, out bool sectors, out bool reload)
    {
        foreach (var path in new[] { Folder, Program })
            if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
        var chosen = Resolve();
        if ((File.GetAttributes(chosen.Path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
        var file = new ProfileFile(chosen.Path);
        try
        {
            if (file.Length is < 128 or > 327680 || Hash(file) != chosen.Digest) throw new InvalidDataException();
            profile = chosen.Digest.Substring(0, 24);
            file.Position = 0;
            using var reader = new StreamReader(file, Encoding.ASCII, false, 128, true);
            var match = Regex.Match(reader.ReadLine() ?? "", @"\A# GX1 ([A-Za-z0-9._-]{1,48}) ([A-F0-9]{64}) ([A-Za-z0-9 -]{1,36})\|([A-Za-z0-9 -]{1,36})\z");
            if (!match.Success) throw new InvalidDataException();
            process = match.Groups[1].Value;
            binary = match.Groups[2].Value;
            exercises = new[] { match.Groups[3].Value, match.Groups[4].Value };
            // This line is covered by the same signature and open handle as the worker.
            villages = reader.ReadLine() == "# GX1 PrivateVillage/1";
            openField = villages && reader.ReadLine() == "# GX1 OpenField/1";
            campaign = openField && reader.ReadLine() == "# GX1 Campaign/1";
            assaultMode = campaign && reader.ReadLine() == "# GX1 Assault/1";
            sectors = assaultMode && reader.ReadLine() == "# GX1 Sectors/1";
            reload = sectors && reader.ReadLine() == "# GX1 Reload/1";
            file.GuestTouch = reload && reader.ReadLine() == "# GX1 GuestTouch/1";
            file.Training = file.GuestTouch && reader.ReadLine() == "# GX1 Training/1";
            return file;
        }
        catch { file.Dispose(); throw; }
    }

    internal sealed class RuntimeMismatch : IOException
    {
        internal readonly string Title;
        internal RuntimeMismatch(Stream file, string missing, string mismatched, string unreadable)
            : base(Describe(file, missing, mismatched, unreadable))
        {
            Title = missing.Length > 0 ? "Studio repair needed" :
                mismatched.Length > 0 ? "Controller update needed" : "Runtime check incomplete";
        }

        static string Describe(Stream file, string missing, string mismatched, string unreadable)
        {
            string repair = missing.Length > 0 ? $"Studio is missing {missing}. " : "";
            string access = unreadable.Length > 0 ? $"Could not read {unreadable}. Check for a file lock or denied access. " : "";
            if (mismatched.Length == 0)
                return repair + access + (missing.Length > 0 ? "Repair Studio, then recheck." : "Recheck when access is restored.");
            string version = file is FileStream signed
                ? Regex.Match(Path.GetFileName(signed.Name), @"^Control-03-([0-9]{4})\.ps1$").Groups[1].Value
                : "";
            string label = version.Length == 4 ? $"Controller {version}" : "The controller";
            string fix = missing.Length > 0 ? "Repair Studio and install" : "Install";
            return $"{repair}{label} does not match {mismatched}. {access}{fix} the signed controller update for this build, then recheck.";
        }
    }

    // Only diagnose literal pins on the already verified file. The signed
    // worker remains authoritative and verifies its inputs again on use.
    internal static void CheckRuntime(Stream file, string root)
    {
        file.Position = 0;
        using var reader = new StreamReader(file, Encoding.ASCII, false, 4096, true);
        string script = reader.ReadToEnd();
        var missing = new List<string>();
        var mismatched = new List<string>();
        var unreadable = new List<string>();
        foreach (var name in new[] { "reflexcore.exe", "reflex-vision-capture.exe" })
        {
            string marker = "Pin \"$Studio\\target\\release\\" + name + "\" '";
            int index = script.IndexOf(marker, StringComparison.Ordinal);
            if (index < 0) continue; // Older profiles may not declare both pins.
            index += marker.Length;
            if (index + 64 >= script.Length || script[index + 64] != '\'') continue;
            string expected = script.Substring(index, 64);
            if (!Regex.IsMatch(expected, @"\A[A-F0-9]{64}\z")) continue;
            string path = Path.Combine(root, "target", "release", name);
            try
            {
                using var binary = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
                if (binary.Length > 256L * 1024 * 1024 || Hash(binary) != expected) mismatched.Add(name);
            }
            catch (Exception ex) when (ex is FileNotFoundException or DirectoryNotFoundException) { missing.Add(name); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or System.Security.SecurityException)
            {
                unreadable.Add(name);
            }
        }
        if (missing.Count + mismatched.Count + unreadable.Count > 0)
            throw new RuntimeMismatch(file, string.Join(" and ", missing), string.Join(" and ", mismatched),
                string.Join(" and ", unreadable));
    }

    static bool Matches(VisionWindowSource source, string name, string digest)
    {
        using var process = Process.GetProcessById(source.Pid);
        if (!string.Equals(process.ProcessName, name, StringComparison.OrdinalIgnoreCase) ||
            process.StartTime.ToUniversalTime().ToFileTimeUtc() != source.CreationFileTime ||
            process.MainWindowHandle != source.Window || !ObservationWindows.Measure(source.Window, source.Pid, out _)) return false;
        using var binary = new FileStream(process.MainModule.FileName, FileMode.Open, FileAccess.Read, FileShare.Read);
        return binary.Length < 256L * 1024 * 1024 && Hash(binary) == digest;
    }

    internal static (string[] Exercises, List<VisionWindowSource> Windows, string Profile, bool Villages, bool OpenField, bool Campaign, bool AssaultMode, bool Sectors, bool Reload, bool GuestTouch, bool Training) Scan(string root)
    {
        using var file = Open(out var name, out var digest, out var exercises, out var profile, out var villages, out var openField, out var campaign, out var assaultMode, out var sectors, out var reload);
        CheckRuntime(file, root);
        var choices = new List<VisionWindowSource>();
        foreach (var source in ObservationWindows.Choices())
            try
            {
                if (Matches(source, name, digest)) choices.Add(source);
            }
            catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or InvalidOperationException or
                                       ArgumentException or IOException or UnauthorizedAccessException) { }
        return (exercises, choices, profile, villages, openField, campaign, assaultMode, sectors, reload, file.GuestTouch, file.Training);
    }

    // One request, one transport. An older worker rejects the longer line
    // even if it is invoked by a newer client. No ambient setting enables it.
    internal static string InputSuffix(GameXAction action, int touch, bool supported)
    {
        if (touch == 0) return "";
        if (touch is not (1 or 2) || !supported ||
            action is not (GameXAction.Random or GameXAction.Here or GameXAction.Goblins))
            throw new InvalidDataException();
        return touch == 2 ? " T2" : " T1";
    }

    internal static string TrainingSuffix(GameXAction action, int touch, int assault, int engine, int previous, bool supported)
    {
        if (previous == -1) return "";
        if (!supported || action != GameXAction.Random || touch != 2 || assault is not (1 or 2) ||
            engine != 0 || !VillageContract.ValidScore(previous / 101, previous % 101))
            throw new InvalidDataException();
        return " R" + previous.ToString(CultureInfo.InvariantCulture);
    }

    internal static GameXUpdate Run(string root, VisionWindowSource source, GameXAction action, int exercise, bool nativeOnly,
        uint mark, Guid id, string expectedProfile, CancellationToken cancel, Action<GameXUpdate> report, int assault = 0,
        int engine = 0, int touch = 0, int previous = -1)
    {
        cancel.ThrowIfCancellationRequested();
        using var file = Open(out var name, out var digest, out var exercises, out var profile, out var villages, out var openField, out var campaign, out var assaultMode, out var sectors, out var reload);
        if (action == GameXAction.Reload && (!reload || exercise != 0 || !nativeOnly))
            throw new InvalidDataException();
        if (engine is < 0 or > 3 || engine != 0 && (!sectors || assault == 0))
            throw new InvalidDataException();
        if (assault is < 0 or > 2 || assault != 0 && (!assaultMode || action is not (GameXAction.Random or GameXAction.Here or GameXAction.Goblins)))
            throw new InvalidDataException();
        if (action is GameXAction.Random or GameXAction.Here or GameXAction.Goblins &&
            (!villages || nativeOnly != (engine < 2) || exercise != 0 || action == GameXAction.Here && !openField ||
             action == GameXAction.Goblins && !campaign))
            throw new InvalidDataException();
        if (expectedProfile != profile || !Matches(source, name, digest) || exercise < 0 || exercise > exercises.Length)
            throw new InvalidDataException();
        using var exclusive = new Mutex(true, @"Local\ReflexCore.SupervisedPractice", out var owns);
        if (!owns) throw new InvalidOperationException();
        try
        {
            return Request(root, source, action, exercise, nativeOnly, mark, id, cancel, update =>
            {
                update.Profile = profile;
                report(update);
            }, file, profile, assault, engine, InputSuffix(action, touch, file.GuestTouch) +
                TrainingSuffix(action, touch, assault, engine, previous, file.Training));
        }
        finally { exclusive.ReleaseMutex(); }
    }

    internal static ProcessStartInfo WorkerStart(string root, FileStream verified)
    {
        var start = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe"),
            "-NoLogo -NoProfile -NonInteractive -STA -File \"" + (verified?.Name ?? Program) + "\"")
        {
            WorkingDirectory = root, UseShellExecute = false, CreateNoWindow = true,
            RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true
        };
        start.EnvironmentVariables["REFLEX_GAME_X_ROOT"] = root;
        // Optional terminal vocabulary for compatible private profiles.
        // Older profiles retain the original one-way GX1 contract.
        start.EnvironmentVariables["REFLEX_GAME_X_RESULTS"] = "2";
        start.EnvironmentVariables["REFLEX_GAME_X_FIELD"] = "1";
        start.EnvironmentVariables["REFLEX_GAME_X_OPENINGS"] = "1";
        start.EnvironmentVariables["REFLEX_GAME_X_FRONT"] = "1";
        start.EnvironmentVariables["REFLEX_GAME_X_POWER_READBACK"] = "1";
        start.EnvironmentVariables["REFLEX_GAME_X_GROUND"] = "1";
        // A Studio launched from pwsh can otherwise pass PowerShell Core
        // module paths to Windows PowerShell, breaking its built-in cmdlets.
        // Let this child rebuild its defaults. Leave the host untouched.
        start.EnvironmentVariables.Remove("PSModulePath");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_EXPERIMENTAL");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_ENGINE");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_SIEGE");
        start.EnvironmentVariables.Remove(StrategyMenuContrast.Option);
        return start;
    }

    static GameXUpdate Request(string root, VisionWindowSource source, GameXAction action, int exercise, bool nativeOnly,
        uint mark, Guid id, CancellationToken cancel, Action<GameXUpdate> report, FileStream verified, string profile, int assault, int engine, string inputSuffix)
    {
        var token = id.ToString("N");
        using var stop = new EventWaitHandle(false, EventResetMode.ManualReset, @"Local\ReflexCore.GameX." + token, out var created);
        if (!created) throw new InvalidDataException();
        var start = WorkerStart(root, verified);
        // The pre-series guest reader asks Studio for a 960-wide copy, then
        // applies fixed OCR thresholds to it. Newer readers own their retries.
        if (verified is ProfileFile { GuestTouch: true, Training: false })
        {
            if (action == GameXAction.Random && inputSuffix.Length != 0)
                start.EnvironmentVariables[StrategyMenuContrast.Option] = "1";
            else if (action == GameXAction.Reload)
                start.EnvironmentVariables[StrategyMenuContrast.Option] = StrategyMenuContrast.Reload;
        }
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_AIR");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_FLIGHT");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_HUD");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_PANEL");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_TACTICS");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_VANGUARD");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_FINISH");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_KEYS");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_ABILITY");
        start.EnvironmentVariables.Remove("REFLEX_GAME_X_FORMATION");
        if (action is GameXAction.Random or GameXAction.Here or GameXAction.Goblins)
        {
            start.EnvironmentVariables["REFLEX_GAME_X_FLIGHT"] = "1";
            start.EnvironmentVariables["REFLEX_GAME_X_HUD"] = "1";
            start.EnvironmentVariables["REFLEX_GAME_X_TACTICS"] = "1";
            start.EnvironmentVariables["REFLEX_GAME_X_VANGUARD"] = "1";
            start.EnvironmentVariables["REFLEX_GAME_X_FINISH"] = "1";
            start.EnvironmentVariables["REFLEX_GAME_X_KEYS"] = "1";
            start.EnvironmentVariables["REFLEX_GAME_X_ABILITY"] = "1";
            start.EnvironmentVariables["REFLEX_GAME_X_FORMATION"] = "1";
            start.EnvironmentVariables["REFLEX_GAME_X_SIEGE"] = "1";
            if (assault != 0)
            {
                start.EnvironmentVariables["REFLEX_GAME_X_EXPERIMENTAL"] = assault.ToString(CultureInfo.InvariantCulture);
                start.EnvironmentVariables["REFLEX_GAME_X_PANEL"] = "1";
                start.EnvironmentVariables["REFLEX_GAME_X_ENGINE"] = engine.ToString(CultureInfo.InvariantCulture);
            }
            string examples = assault == 0 ? VillageRecord.MatchedAirRuns(VillageRecord.Location, profile, action == GameXAction.Goblins) : "";
            if (examples.Length > 0) start.EnvironmentVariables["REFLEX_GAME_X_AIR"] = examples;
        }
        cancel.ThrowIfCancellationRequested();
        var owner = new VisionWorker(start);
        using var child = owner.Child;
        try
        {
            // The profile checks this event again at dispatch. Give cancellation
            // a short window to release a held button and settle a provider lease.
            using var expiry = new CancellationTokenSource(TimeSpan.FromMinutes(7));
            using var linked = CancellationTokenSource.CreateLinkedTokenSource(cancel, expiry.Token);
            using var hardStop = new Timer(_ => owner.Stop(true), null, Timeout.Infinite, Timeout.Infinite);
            using var registration = linked.Token.Register(() => { stop.Set(); hardStop.Change(5000, Timeout.Infinite); });
            var contract = new GameXContract(action, token, exercise) { NativeOnly = nativeOnly, Assault = assault, Engine = engine };
            GameXUpdate terminal = null;
            linked.Token.ThrowIfCancellationRequested();
            child.StandardInput.WriteLine(FormattableString.Invariant(
                $"GX1 {token} {action} {source.Pid} {source.Window.ToInt64()} {source.CreationFileTime} {mark} {exercise} {(nativeOnly ? 1 : 0)}{inputSuffix}"));
            child.StandardInput.Close();
            var line = new StringBuilder(128);
            var pipe = child.StandardOutput.BaseStream;
            int count = 0;
            for (int c; (c = pipe.ReadByte()) != -1;)
            {
                if (c == 13) { if (pipe.ReadByte() != 10) throw new InvalidDataException(); c = 10; }
                if (c == 10)
                {
                    // A request can have six maps (initial + four fits +
                    // selected entries), 104 monotone HUD changes, up to 59
                    // nonempty waves and a bounded set of control messages.
                    if (++count > 320) throw new InvalidDataException();
                    var update = contract.Read(line.ToString());
                    line.Clear();
                    if (contract.Complete) terminal = update;
                    else if (update != null && !linked.IsCancellationRequested) report(update);
                    continue;
                }
                if (c < 32 || c > 126 || line.Length >= 160) throw new InvalidDataException();
                line.Append((char)c);
            }
            cancel.ThrowIfCancellationRequested();
            if (expiry.IsCancellationRequested || !child.WaitForExit(2000)) throw new TimeoutException();
            if (line.Length != 0 || !contract.Complete || child.ExitCode != 0 || terminal == null)
                throw new InvalidDataException();
            return terminal;
        }
        finally
        {
            stop.Set();
            owner.Stop(false);
            child.WaitForExit(1000);
        }
    }
}

internal enum GameXAction { Check, Find, Open, Again, Plan, Play, Random, Here, Goblins, Reload }

internal enum VillageOutcome { None, FinalUnavailable, FinalConfirmed }

internal sealed class GameXUpdate
{
    internal string Kind, Text, Profile;
    internal VillageOutcome VillageResult;
    internal int[] Numbers;
    internal VillageContract.Area Zone;
    internal int[][] Map;
    internal int Exercise;
    // Local to the strict decoder. A worker cannot request that Studio open Scout.
    internal bool ReaderUnavailable;
}

// One-way status only. The coarse 30 by 16 display cannot instruct the pointer.
// Buffer all rows and withhold the score until the child exits successfully.
internal sealed class GameXContract
{
    readonly GameXAction action;
    readonly string prefix;
    readonly int selected;
    readonly VillageContract village;
    internal int Engine
    {
        set
        {
            if (value is < 0 or > 3 || value != 0 && (village == null || village.Assault == 0) || phase != 0)
                throw new InvalidDataException();
            if (village != null) village.Engine = value;
        }
    }

    internal int Assault
    {
        set
        {
            if (value is < 0 or > 2 || value != 0 && village == null || phase != 0) throw new InvalidDataException();
            if (village != null) village.Assault = value;
        }
    }
    bool thinking, planned, acting, watching, opening, early;
    int exercise, views, groups, applied, rows, chosen, widened;
    bool drawingOutline, hasOutline, routes;
    int allocations, phase, scrolls;
    bool reconnecting;
    internal bool NativeOnly { get; set; }
    string screen;
    int[] board, progress, score;
    int[][] map;
    internal bool Complete { get; private set; }

    internal GameXContract(GameXAction action, string token, int selected)
    {
        this.action = action;
        this.selected = selected;
        if (action is GameXAction.Random or GameXAction.Here or GameXAction.Goblins) village = new VillageContract(action);
        prefix = "GX1 " + token + " ";
    }

    internal GameXUpdate Read(string line)
    {
        if (Complete || !line.StartsWith(prefix, StringComparison.Ordinal)) throw new InvalidDataException();
        var parts = line.Substring(prefix.Length).Split(' ');
        string kind = parts[0];
        int[] v = new int[parts.Length - 1];
        for (int i = 0; i < v.Length; i++)
            if (!int.TryParse(parts[i + 1], NumberStyles.None, CultureInfo.InvariantCulture, out v[i]))
                throw new InvalidDataException();
        bool Args(params int[] max) => v.Length == max.Length && !v.Where((n, i) => n < 0 || n > max[i]).Any();
        if (village != null)
        {
            if (NativeOnly != (village.Engine < 2) || selected != 0 || village.Engine != 0 && village.Assault == 0)
                throw new InvalidDataException();
            if (kind == "blocked" || phase == 4)
            {
                if (phase != 4 && v.Length == 1 && v[0] >= 44) throw new InvalidDataException();
                var status = village.Read(kind, v);
                if (kind == "blocked" && phase == 2 && v[0] == 94)
                    status.Text = "The private reader did not start. Check the installed controller and runtime before scanning.";
                Complete = kind is "blocked" or "done";
                return status;
            }
            if (kind != "phase") throw new InvalidDataException();
        }
        if (action == GameXAction.Reload && (kind is not ("phase" or "reconnect" or "resumed" or "village" or "done" or "blocked") ||
            kind == "village" && (phase < 4 || screen != null))) throw new InvalidDataException();
        if (reconnecting && kind is not ("resumed" or "blocked") ||
            phase is > 0 and < 4 && kind is not ("phase" or "blocked") ||
            map != null && kind is not ("row" or "blocked") ||
            early && kind is not ("score" or "defeat" or "done" or "blocked") ||
            score != null && kind is not ("done" or "blocked")) throw new InvalidDataException();
        bool mayPlan = action is GameXAction.Plan or GameXAction.Play;
        int total = exercise == 1 ? 59 : 26;
        string text;
        switch (kind)
        {
            case "phase" when Args(4) && v[0] == phase + 1 && screen == null && !reconnecting:
                phase = v[0];
                text = phase switch
                {
                    1 => "Checking the private session…",
                    2 => "Preparing vision and control…",
                    3 => "Capturing the selected window…",
                    _ => "Recognizing the current screen…"
                };
                break;
            case "reconnect" when Args() && screen == null && !reconnecting && phase == 4 &&
                    action is GameXAction.Find or GameXAction.Open or GameXAction.Play or GameXAction.Reload:
                reconnecting = true;
                text = "Session idle. Reconnecting once and checking the new screen…";
                break;
            case "resumed" when Args() && reconnecting && screen == null:
                reconnecting = false;
                phase++;
                text = "Private connection restored. Scanning again…";
                break;
            case "scroll" when Args(12, 1) && v[0] == scrolls + 1 && screen == "practice" &&
                    action is GameXAction.Find or GameXAction.Open or GameXAction.Play:
                scrolls = v[0];
                text = $"Looking for {(v[1] == 1 ? "earlier" : "later")} entries   ·   Scroll {scrolls}/12   ·   Checking the list";
                break;
            case "armyReady" when phase == 4 && screen == null && action == GameXAction.Check && Args(60) && v[0] >= 2:
                screen = "armyReady";
                text = $"My Army  ·  {v[0]} units in the leading stack. Choose Random village for one private match.";
                break;
            case "village": case "tabs": case "practice": case "target": case "field": case "result":
                bool named = kind is "target" or "field" or "result";
                if (named ? !Args(2) || v[0] == 0 : !Args()) throw new InvalidDataException();
                if (views > 0 || screen == "field" || thinking || screen != null &&
                    (action is GameXAction.Check or GameXAction.Plan || kind == screen)) throw new InvalidDataException();
                if (action == GameXAction.Again && (screen == null ? kind != "result" :
                    kind != "field" || v[0] != exercise)) throw new InvalidDataException();
                if (kind == "field" && screen == "target" && v[0] != exercise) throw new InvalidDataException();
                exercise = named ? v[0] : 0;
                if (selected > 0 && action != GameXAction.Check && kind is "field" or "target" && selected != exercise)
                    throw new InvalidDataException();
                opening |= kind == "result";
                screen = kind;
                text = kind switch
                {
                    "village" => "Home screen", "tabs" => "Mode selection", "practice" => "Practice list",
                    "target" => "Practice found", "field" => "Training field", _ => "Previous result"
                };
                break;
            // A partial silhouette is useful to the operator. It cannot satisfy
            // a complete board, authorize planning or provide coordinates.
            case "outline" when Args(2) && v[0] == exercise && screen == "field" &&
                    action != GameXAction.Find && views == 0 && !hasOutline:
                drawingOutline = true;
                map = new int[16][];
                rows = chosen = 0;
                return null;
            case "widen" when Args(4) && v[0] == widened + 1 && views == 0 && hasOutline &&
                    action is GameXAction.Open or GameXAction.Again or GameXAction.Play:
                widened++;
                hasOutline = false;
                text = $"Zooming out and checking the field again · {widened}/4";
                break;
            case "board" when Args(2, 64, 43744, 3600000, 1) && screen == "field" && action != GameXAction.Find &&
                    !acting && v[0] == exercise && v[1] >= 4 && v[2] >= 3 && v[3] > 0 &&
                    (exercise == 1 || v[4] == 0) && (views == 0 || views == 1 && planned):
                board = v;
                map = new int[16][];
                rows = chosen = 0;
                return null;
            case "row" when map != null && Args(15, 0x3fffffff, 0x3fffffff, 0x3fffffff, 0x3fffffff)
                    && v[0] == rows && (v[4] & ~v[3]) == 0 && (!drawingOutline || (v[2] | v[3] | v[4]) == 0):
                for (int bits = v[4]; bits > 0; bits &= bits - 1) chosen++;
                map[rows++] = v;
                if (rows < map.Length) return null;
                if (drawingOutline)
                {
                    if (!map.Any(r => r[1] != 0)) throw new InvalidDataException();
                    var partial = new GameXUpdate { Kind = "outline", Text = "Checking the lineup and visible boundary",
                        Numbers = Array.Empty<int>(), Map = map, Exercise = exercise };
                    drawingOutline = false;
                    hasOutline = true;
                    map = null;
                    return partial;
                }
                if (chosen != groups || !map.Any(r => r[1] != 0) || !map.Any(r => r[2] != 0) || !map.Any(r => r[3] != 0))
                    throw new InvalidDataException();
                var ready = new GameXUpdate { Kind = "board", Text = planned ? "Entry points selected" : "Field scanned",
                    Numbers = board, Map = map, Exercise = exercise };
                map = null;
                views++;
                return ready;
            case "routes" when Args(100000, 100000, 100000) && v.All(n => n > 0) &&
                    views == 1 && !thinking && !routes:
                routes = true;
                text = "Compared three routes";
                break;
            case "thinking" when Args() && views == 1 && routes && !thinking && mayPlan:
                thinking = true;
                text = "Choosing a strategy locally";
                break;
            case "plan": case "ranked":
                if (!Args(3, 1, 1, 2, 2, 1, 60000) || v[0] == 0 || !thinking || planned ||
                    (kind == "ranked") != (v[6] == 0) || NativeOnly && kind != "ranked")
                    throw new InvalidDataException();
                planned = true;
                groups = v[0];
                text = kind == "plan" ? "Local model strategy ready" : "Strategy selected by local route ranking";
                break;
            case "executing" when Args() && action == GameXAction.Play && views == 2 && !acting:
                acting = true;
                text = "Deploying on the live field";
                break;
            case "wave" when Args(4, total) && acting && !watching && v[0] > 0 && v[1] > 0 &&
                    (exercise == 1 || v[0] != 3) && allocations + v[1] <= total && allocations - applied is >= 0 and < 5:
                allocations += v[1];
                string role = v[0] switch { 1 => "main group", 2 => "support", 3 => "reserve", _ => "cleanup" };
                text = $"Deploying {role} · {v[1]} planned";
                break;
            case "applied" when Args(total) && v[0] == Math.Min(total, applied + 5) && v[0] <= allocations &&
                    applied < total && acting && !watching:
                applied = v[0];
                text = "Reading changes on screen";
                break;
            case "watching" when Args() && acting && applied == total && !watching:
                watching = true;
                text = "Deployment complete. Watching for the result.";
                break;
            case "ended" when Args(total - 1) && acting && !watching && v[0] > 0 &&
                    v[0] >= applied && v[0] - applied < 5 && v[0] <= allocations:
                // This is a stop signal, never proof that every planned action
                // was applied or that the visible result is a win.
                applied = v[0];
                early = watching = true;
                text = "Battle ended early. Checking the result.";
                break;
            case "progress" when Args(3, 100) && acting && (v[0] < 3 || v[1] == 100) && (v[0] < 2 || v[1] >= 50) &&
                    (v[0] == 0 || v[1] > 0) && (progress == null ||
                        v[0] >= progress[0] && v[1] >= progress[1] && (v[0] > progress[0] || v[1] > progress[1])):
                progress = v;
                text = "Live reading";
                break;
            case "defeat" when Args(0, 49) && (watching || screen == "result" && action == GameXAction.Check):
            case "score" when Args(3, 100) && v[0] > 0 && (watching || screen == "result" && action == GameXAction.Check):
                if ((v[0] == 3) != (v[1] == 100) || (v[0] > 0 && v[1] == 0) || (v[0] == 2 && v[1] < 50) ||
                    progress != null && (v[0] < progress[0] || v[1] < progress[1])) throw new InvalidDataException();
                score = v;
                return null;
            case "done" when Args():
                if (!(action switch
                {
                    GameXAction.Check => screen != null && (screen != "field" || views == 1) && (screen != "result" || score != null),
                    GameXAction.Find => screen is "target" or "field",
                    GameXAction.Reload => screen == "village",
                    GameXAction.Open => views == 1,
                    GameXAction.Again => opening && views == 1,
                    GameXAction.Plan => planned && views == 2,
                    GameXAction.Play => score != null && watching,
                    _ => false
                })) throw new InvalidDataException();
                Complete = true;
                v = score ?? Array.Empty<int>();
                text = action != GameXAction.Reload ? "Complete" : phase == 5 ?
                    "Game reloaded. Home screen confirmed." : "Already connected. Home screen confirmed. No input sent.";
                break;
            case "blocked" when action == GameXAction.Check && phase == 4 && screen == null &&
                    Args(48) && v[0] >= 44:
                Complete = true;
                text = VillageContract.ArmyIssue(v[0], true);
                break;
            case "blocked" when Args(25) && (v[0] < 20 || v[0] <= 22 && screen == null && phase >= 4 ||
                    v[0] > 22 && screen == "practice" && action is GameXAction.Find or GameXAction.Open or GameXAction.Play):
                Complete = true;
                text = v[0] switch
                {
                    0 when phase == 1 => "Private session check stopped before capture. Keep the emulator connected and try Scan only.",
                    0 when phase == 2 => "The private session passed but the reader did not finish starting. Check the installed profile.",
                    0 when phase == 3 => "Capture did not finish. Restore the practice window and try Scan only.",
                    0 when planned || acting => "Control stopped after planning. Check the field and the last confirmed change before retrying.",
                    0 when phase >= 4 => "The reader stopped during screen recognition. Check the current view with Scan only.",
                    1 => "Select the authorized practice window again.",
                    2 when action == GameXAction.Check => "Private session not confirmed. Check the emulator connection. For read-only analysis, choose Watch in Oracle.",
                    2 => "Open the private practice session and check the emulator connection.",
                    3 => "Screen not recognized. Close any open panels and use Scan only on the home screen or a supported practice field.",
                    4 => "Cannot read the field. Let the game finish loading and keep the window still. Studio measures the visible game area automatically.",
                    5 => "Control released after input or a window change.",
                    6 => "The model is busy or memory is low. No new plan was applied.",
                    7 => "Check the local model in Models. No compatible decision was returned.",
                    8 => "Field changed while reading it. Leave the camera still and check the screen.",
                    9 => "Effect unclear. Control stopped without repeating the action.",
                    10 => "Final score unavailable. Use Scan only to read a visible result.",
                    11 => "Play again needs the result screen of this practice.",
                    12 when action == GameXAction.Reload => "The session is online, but Home is not visible. No reload sent.",
                    12 => "Choose the current exercise or return to Practice to switch.",
                    13 => "The full starting lineup is missing. Open a fresh training field with all units available.",
                    14 => "The deployment edge is partly hidden. Zoom out until the red outline is visible.",
                    15 => "Could not locate the training targets. Center the field and zoom out one step.",
                    16 => "The current screen does not match the selected exercise. Select Auto-detect or check the field.",
                    17 => "The private reader could not start. Check the installed profile and Windows PowerShell.",
                    18 => "No safe plan remained after the field changed. Check the field before trying again.",
                    19 => "Could not read the battle controls and damage together. Keep the field visible, then use Scan only.",
                    20 => "Session idle. Find practice or Scan & Battle can reconnect once. No input sent.",
                    21 => "Could not confirm the reconnected session. Check the game before retrying.",
                    22 when action == GameXAction.Reload => "Could not confirm the inactivity prompt. Check the game window and connection.",
                    22 => "Session offline. If the inactivity prompt is visible, use Reload game and wait for Home.",
                    23 => "No list movement confirmed. Move the pointer over the list, scroll a little and wait for the rows to settle before retrying.",
                    24 => "Exercise not found in the visible rows. Move closer in Practice and try again.",
                    25 => "The list changed before selection. Let it settle and try again.",
                    _ => "Check the private profile and installed runtime."
                };
                // Zero in a blocked packet is an unspecified worker failure.
                // Keep zero for success in the outcome and Bridge records.
                if (v[0] == 0) v[0] = 94;
                break;
            default: throw new InvalidDataException();
        }
        return new GameXUpdate { Kind = kind, Text = text, Numbers = v, Exercise = exercise,
            ReaderUnavailable = action == GameXAction.Check && kind == "blocked" && phase == 2 && v[0] == 94 };
    }
}
