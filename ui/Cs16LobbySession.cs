using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Net;

namespace ReflexCore.Studio;

internal sealed class Cs16LobbySession : IDisposable
{
    const string Schema = "reflexcore.cs16.lobby-status.v1";
    Process worker;
    string session;
    bool stopRequested;
    DateTime lastRead;
    Guid logSession;
    long logStartedAt;
    internal OperationalLog Log { get; set; }
    Dictionary<string, object> packet = new();

    internal string State { get; private set; } = "idle";
    internal string Detail { get; private set; } = "Start a private Dust II lobby.";
    internal string LearningRequest => WidgetSettings.String(packet, "learning_request");
    internal string LearningRequestId => WidgetSettings.String(packet, "learning_request_id");
    internal bool FreshActorPacket
    {
        get
        {
            var actorSession = Actor("actor_session");
            if (actorSession.Length == 0) actorSession = Actor("learning_session");
            if (!Ready || worker.HasExited || actorSession != Identity ||
                !DateTime.TryParseExact(Actor("observed_utc"), "o", CultureInfo.InvariantCulture,
                    DateTimeStyles.RoundtripKind, out var stamp) || stamp.Kind != DateTimeKind.Utc) return false;
            var age = DateTime.UtcNow - stamp;
            return age >= TimeSpan.Zero && age <= TimeSpan.FromSeconds(4);
        }
    }
    internal bool FreshLearningPacket => FreshActorPacket && Actor("learning_session") == Identity;
    internal bool Active => worker != null;
    internal bool Ready => Active && State == "running" && (!OwnerMatch || VerifiedOwnerRoster);
    internal int RequestedT { get; private set; }
    internal int RequestedCT { get; private set; }
    internal bool OwnerMatch => Active && RequestedT > 0;
    internal string OwnerMatchRoster => Ready && OwnerMatch
        ? FormattableString.Invariant($"At round start: {ObservedCount("roster_t")} T and {ObservedCount("roster_ct")} CT Reflex bots. Requested: {RequestedT} T and {RequestedCT} CT.")
        : "";
    double ObservedCount(string key) => packet.TryGetValue("server", out var value) && value is Dictionary<string, object> server
        ? WidgetSettings.Number(server, key, -1) : -1;
    bool VerifiedOwnerRoster
    {
        get
        {
            if (!packet.TryGetValue("server", out var value) || !(value is Dictionary<string, object> server))
                return false;
            var endpoint = ValidateEndpoint(WidgetSettings.String(server, "endpoint"), WidgetSettings.Number(packet, "port", 0));
            return WidgetSettings.String(server, "mode") == "owner-match" &&
                WidgetSettings.String(server, "startup_stage") == "ready" &&
                endpoint.StartsWith(LoopbackPrefix, StringComparison.Ordinal) &&
                ObservedCount("roster_t") == RequestedT &&
                ObservedCount("roster_ct") == RequestedCT;
        }
    }
    internal string WorkerSession => Active ? Path.GetFileName(session) : "";
    internal string Identity => Ready ? WorkerSession : "";
    internal string JoinOffer => Ready ? WidgetSettings.String(packet, "join_offer") : "";
    internal string JoinDetail => Ready ? WidgetSettings.String(packet, "join_detail") : "";
    internal double JoinRevision => Ready ? WidgetSettings.Number(packet, "join_revision", 0) : 0;
    internal bool ReportsJoinDetail => Ready && packet.ContainsKey("join_revision");
    internal bool RestartingClient => Ready && WidgetSettings.Bool(packet, "join_restarting");
    internal string JoinAddress => Ready ? ValidateEndpoint(Server("endpoint"), WidgetSettings.Number(packet, "port", 0)) : "";

    static string ValidateEndpoint(string endpoint, double declaredPort)
    {
        var parts = endpoint.Split(':');
        if (parts.Length != 2 || !IPAddress.TryParse(parts[0], out var address) ||
            address.ToString() != parts[0] || address.AddressFamily != System.Net.Sockets.AddressFamily.InterNetwork ||
            !int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out var port) ||
            port < 1 || port > 65535 || port.ToString(CultureInfo.InvariantCulture) != parts[1] ||
            port != declaredPort) return "";
        var bytes = address.GetAddressBytes();
        if (!(address.Equals(IPAddress.Loopback) || bytes[0] == 10 ||
            (bytes[0] == 172 && bytes[1] >= 16 && bytes[1] <= 31) || (bytes[0] == 192 && bytes[1] == 168))) return "";
        return endpoint;
    }

    const string LoopbackPrefix = "127.0.0.1:";
    const string DefaultPrivateAddress = LoopbackPrefix + "27164";
    string configuredPrivateAddress = DefaultPrivateAddress;
    string configuredLanAddress = "";
    bool lanRequested;

    internal void ReadPrivateCopyProfile(string root)
    {
        string settings = Path.Combine(root ?? "", "data", "settings");
        // The managed profile uses the default port. Only the legacy local
        // profile can configure a different private port.
        var legacy = File.Exists(Path.Combine(settings, "cs16-integration.json"))
            ? null : WidgetSettings.Read(Path.Combine(settings, "cs16-practice.json"));
        configuredPrivateAddress = legacy != null && legacy.TryGetValue("lobby_port", out var port) && port != null
            ? port is int value && value >= 1024 && value <= 65533
                ? LoopbackPrefix + value.ToString(CultureInfo.InvariantCulture) : ""
            : DefaultPrivateAddress;
    }

    internal string ConfiguredCopyAddress(bool lan) => lan ? configuredLanAddress : configuredPrivateAddress;

    void RememberConfiguredLanAddress()
    {
        if (!lanRequested) return;
        // A selected LAN port can be available before admission. Older
        // workers provide the same endpoint only in their server witness.
        var endpoint = packet.ContainsKey("configured_endpoint")
            ? WidgetSettings.String(packet, "configured_endpoint") : Server("endpoint");
        double port = WidgetSettings.Number(packet, "port", 0);
        if (port < 27015 || port > 27019) return;
        var address = ValidateEndpoint(endpoint, port);
        if (address.Length != 0 && !address.StartsWith(LoopbackPrefix, StringComparison.Ordinal))
            configuredLanAddress = address;
    }

    internal bool HasLanEndpoint => JoinAddress is { Length: > 0 } address && !address.StartsWith(LoopbackPrefix, StringComparison.Ordinal);
    internal bool LanNetworkSettingsAvailable => !Active && State == "failed" &&
        WidgetSettings.String(packet, "failure") == "lan_unavailable";
    internal bool PrivateRetryAvailable => !Active && State == "failed" &&
        WidgetSettings.String(packet, "failure") is "lan_unavailable" or "lan_ports_busy" or "lan_ports_unknown";
    internal string Actor(string key) =>
        packet.TryGetValue("actor", out var actor) && actor is Dictionary<string, object> values
            ? WidgetSettings.String(values, key) : "";
    internal string Server(string key) =>
        packet.TryGetValue("server", out var server) && server is Dictionary<string, object> values
            ? WidgetSettings.String(values, key) : "";
    internal string PlayerReply(string key) =>
        packet.TryGetValue("selected_player", out var reply) && reply is Dictionary<string, object> values
            ? WidgetSettings.String(values, key) : "";

    internal string PracticeBinding()
    {
        try
        {
            Refresh();
            if (OwnerMatch || !FreshActorPacket || stopRequested || HasLanEndpoint ||
                !JoinAddress.StartsWith(LoopbackPrefix, StringComparison.Ordinal)) return "";
            using var owner = Process.GetCurrentProcess();
            if (PlayerReply("studio_pid") != owner.Id.ToString(CultureInfo.InvariantCulture) ||
                PlayerReply("studio_created") != owner.StartTime.ToUniversalTime().ToFileTimeUtc().ToString(CultureInfo.InvariantCulture) ||
                PlayerReply("worker_pid") != worker.Id.ToString(CultureInfo.InvariantCulture) ||
                PlayerReply("worker_created") != worker.StartTime.ToUniversalTime().ToFileTimeUtc().ToString(CultureInfo.InvariantCulture))
                return "";
            return ReflexCore.SharedControl.PracticeTarget.Describe(packet);
        }
        catch { return ""; }
    }

    internal string DevCamera(string key) =>
        Ready && packet.TryGetValue("dev_camera", out var source) && source is Dictionary<string, object> values
            ? WidgetSettings.String(values, key) : "";

    internal bool TryGetDevCamera(out int pid, out long created)
    {
        pid = 0;
        created = 0;
        var spectatorPort = DevCamera("spectator_port");
        var actorUser = DevCamera("actor_userid");
        return FreshActorPacket &&
            int.TryParse(spectatorPort, NumberStyles.None, CultureInfo.InvariantCulture, out var port) &&
            port >= 1024 && port <= 65535 && spectatorPort == Actor("dev_spectator_port") &&
            uint.TryParse(actorUser, NumberStyles.None, CultureInfo.InvariantCulture, out var user) &&
            user > 0 && actorUser == Actor("teammate_userid") &&
            int.TryParse(DevCamera("pid"), NumberStyles.None, CultureInfo.InvariantCulture, out pid) && pid > 0 &&
            long.TryParse(DevCamera("created"), NumberStyles.None, CultureInfo.InvariantCulture, out created) && created > 0;
    }

    internal string DevStop => Ready ? WidgetSettings.String(packet, "dev_stop") : "";

    internal string RequestSelectedPlayer(Process client, string mode, int user, bool preserveBindings)
    {
        if (!Ready || OwnerMatch || client.HasExited || user < 0 || (mode != "connected" && mode != "disconnected"))
            throw new InvalidOperationException("The selected game or Studio server is no longer available.");
        string id = Guid.NewGuid().ToString("N");
        long created = client.StartTime.ToUniversalTime().ToFileTimeUtc();
        string policy = preserveBindings && mode == "connected" ? " preserve_bindings" : "";
        WidgetSettings.Write(Path.Combine(session, "player.request"), FormattableString.Invariant(
            $"{id} {mode} {client.Id} {created} {user}{policy}"));
        return id;
    }

    internal static string PowerShell => Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe");
    internal static string Quote(string value) => "\"" + value.Replace("\"", "\\\"") + "\"";

    internal void Start(string root, bool advertise = false, bool devTest = false, bool isolateServer = false, int requestedT = 0, int requestedCT = 0)
    {
        if (Active) return;
        if (requestedT < 0 || requestedT > 2 || requestedCT < 0 || requestedCT > 2 ||
            (requestedT == 0) != (requestedCT == 0) || (requestedT > 0 && (advertise || devTest)))
            throw new InvalidOperationException("Reflex match presets require a private Studio session.");
        RequestedT = requestedT;
        RequestedCT = requestedCT;
        lanRequested = advertise;
        if (advertise) configuredLanAddress = "";
        else ReadPrivateCopyProfile(root);
        var script = Path.Combine(root, "tools", "ReflexCore-CS16Lobby.ps1");
        if (!File.Exists(script)) throw new IOException("The local lobby launcher is unavailable.");
        var parent = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "ReflexCore", "runtime", "cs16-lobby");
        logSession = Guid.NewGuid();
        session = Path.Combine(parent, logSession.ToString("N"));
        Directory.CreateDirectory(session);
        stopRequested = false;
        lastRead = DateTime.MinValue;
        packet.Clear();
        State = "starting";
        Detail = RequestedT > 0 ? "Preparing a private Reflex match." : "Starting the owned local lobby.";
        logStartedAt = Log?.Enabled == true ? Stopwatch.GetTimestamp() : 0;
        Record(OperationalEvent.LobbyStarting);
        using var owner = Process.GetCurrentProcess();
        string arguments = "-NoLogo -NoProfile -NonInteractive -ExecutionPolicy Bypass -File " + Quote(script) +
            " -ServiceRoot " + Quote(session) + " -OwnerProcessId " + owner.Id.ToString(CultureInfo.InvariantCulture) +
            " -OwnerCreationFileTime " + owner.StartTime.ToUniversalTime().ToFileTimeUtc().ToString(CultureInfo.InvariantCulture) +
            (advertise ? " -ShowLan" : "") + (devTest ? " -DevTest" : "") + (isolateServer ? " -IsolateServer" : "") +
            (RequestedT > 0 ? FormattableString.Invariant($" -OwnerMatchT {RequestedT} -OwnerMatchCT {RequestedCT}") : "");
        try
        {
            worker = Process.Start(new ProcessStartInfo(PowerShell, arguments)
            {
                WorkingDirectory = root,
                UseShellExecute = false,
                CreateNoWindow = true,
                WindowStyle = ProcessWindowStyle.Hidden
            });
            if (worker == null) throw new IOException("The local lobby worker could not start.");
        }
        catch (Exception ex) when (ex is IOException || ex is System.ComponentModel.Win32Exception ||
            ex is InvalidOperationException || ex is UnauthorizedAccessException)
        {
            State = "failed";
            Detail = ex.Message;
            Record(OperationalEvent.LobbyLaunchFailed);
            throw;
        }
    }

    internal void Request(string kind, string value)
    {
        if (!Ready) throw new InvalidOperationException("The Studio server is not ready.");
        if (OwnerMatch) throw new InvalidOperationException("Open Counter-Strike and use the private match join command.");
        if (kind != "join" && kind != "goal" && kind != "aim" && kind != "learning" && kind != "pilot-link" &&
            kind != "dev-start" && kind != "dev-stop" && kind != "dev-camera")
            throw new ArgumentOutOfRangeException(nameof(kind));
        WidgetSettings.Write(Path.Combine(session, kind + ".request"), value);
    }

    internal string RequestLearning(string mode)
    {
        if (!Ready) throw new InvalidOperationException("The owned lobby is not running.");
        if (OwnerMatch) throw new InvalidOperationException("Learning requires a local teammate session.");
        if (mode != "off" && mode != "observe" && mode != "learn") throw new ArgumentOutOfRangeException(nameof(mode));
        if (!packet.ContainsKey("learning_request_id"))
        {
            Request("learning", mode);
            return "";
        }
        string id = Guid.NewGuid().ToString("N");
        Request("learning", id + " " + mode);
        return id;
    }

    internal void Stop()
    {
        if (!Active || stopRequested) return;
        WidgetSettings.Write(Path.Combine(session, "stop.signal"), "stop");
        stopRequested = true;
        State = "stopping";
        Detail = "Stopping the owned local lobby.";
        Record(OperationalEvent.LobbyStopRequested);
    }

    internal void Refresh()
    {
        if (!Active) return;
        // Once exit is observed, read the final packet before releasing the handle.
        // A worker can write failure/stop and exit between two UI polling ticks.
        bool exited = worker.HasExited;
        var status = Path.Combine(session, "status.json");
        var stamp = File.GetLastWriteTimeUtc(status);
        if (exited || stamp != lastRead)
        {
            var next = WidgetSettings.Read(status);
            if (WidgetSettings.String(next, "schema") == Schema &&
                WidgetSettings.String(next, "session") == Path.GetFileName(session))
            {
                lastRead = stamp;
                packet = next;
                RememberConfiguredLanAddress();
                var state = WidgetSettings.String(next, "state");
                if (!stopRequested || state == "stopped" || state == "failed")
                {
                    string previous = State;
                    State = state == "running" || state == "starting" || state == "unresponsive" || state == "stopped" || state == "failed" ? state : "failed";
                    Detail = WidgetSettings.String(next, "detail", "Lobby status unavailable.");
                    if (State == "running" && OwnerMatch && !VerifiedOwnerRoster)
                    {
                        State = "unresponsive";
                        Detail = "The private match has not confirmed its roster and local endpoint.";
                    }
                    if (State != previous) RecordWorkerState();
                }
            }
        }
        if (!exited)
        {
            if (State == "running" && DateTime.UtcNow - lastRead > TimeSpan.FromSeconds(6))
            {
                State = "unresponsive";
                Detail = "No recent status from the server worker. Wait for a fresh status or stop this server.";
                Record(OperationalEvent.LobbyHeartbeatLost);
            }
            return;
        }
        worker.Dispose();
        worker = null;
        if (State != "stopped" && State != "failed")
        {
            State = "failed";
            Detail = "The local lobby worker ended without reporting a terminal result.";
            Record(OperationalEvent.LobbyWorkerLost);
        }
    }

    void RecordWorkerState()
    {
        if (Log?.Enabled != true) return;
        switch (State)
        {
            case "running": Record(OperationalEvent.LobbyReady); break;
            case "stopped": Record(OperationalEvent.LobbyStopped); break;
            case "failed":
                if (WidgetSettings.String(packet, "diagnostic_id") == "filesystem_mount_assertion" ||
                    Detail == "HLDS stopped during startup on a filesystem_stdio.dll assertion (line 84, !m_bMounted).")
                {
                    Record(OperationalEvent.LobbyFilesystemMountAssertion);
                    break;
                }
                Record(WidgetSettings.String(packet, "failure") switch
                {
                    "lan_unavailable" => OperationalEvent.LobbyLanUnavailable,
                    "lan_ports_busy" => OperationalEvent.LobbyLanPortsBusy,
                    "lan_ports_unknown" => OperationalEvent.LobbyLanPortsUnknown,
                    _ => OperationalEvent.LobbyWorkerFailed
                });
                break;
        }
    }

    void Record(OperationalEvent evt)
    {
        if (Log?.Enabled != true) return;
        long? duration = logStartedAt > 0 && evt != OperationalEvent.LobbyStarting
            ? (Stopwatch.GetTimestamp() - logStartedAt) * 1000 / Stopwatch.Frequency : (long?)null;
        Log.Record(evt, logSession, duration);
    }

    public void Dispose()
    {
        try { Stop(); }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
        finally { worker?.Dispose(); worker = null; }
    }
}
