using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;

namespace ReflexCore.Studio;

// Private numeric replay of the selected plan only. No screenshots, player
// names, coordinates, prompts or inferred outcomes for unplayed alternatives.
internal sealed class VillageRecord
{
    const int Limit = 96;
    readonly Guid run;
    readonly DateTime began;
    readonly string profile;
    readonly List<string> frames = new();
    int scanEntries = -1, scanRoutes;
    int exit, navigation, stock, deployed, observed = -1, stars = -1, final = -1, combinations;
    bool opened, unclear, campaign;
    int deck, timing, groups;
    readonly int[] charges = { -1, -1, -1, -1 };
    string spellNote = "";
    int observedHeroes, heroOrders;
    bool airLine;
    readonly string[] heroCards = { "—", "—", "—", "—" };
    string lastSkipped = "";
    string heroNote = "";
    string abilityNote = "";
    int abilityPresses, dimmedCards;
    string finishNote = "";
    // Only confirmed, on-card shortcuts are kept with this live attempt.
    // No raw input, timestamps or keyboard data enter the saved history.
    readonly int[] selections = new int[9], keyCodes = new int[9];

    string Switches => string.Join(" · ", selections.Select((n, i) => n switch
    {
        0 => "",
        1 => $"Key {VillageContract.KeyName(keyCodes[i])}",
        _ => $"Key {VillageContract.KeyName(keyCodes[i])} ×{n}"
    }).Where(key => key.Length != 0));

    internal string SupportStatus
    {
        get
        {
            var keys = Switches;
            var notes = spellNote + heroNote + finishNote + abilityNote;
            if (deck == 0 || charges.All(n => n < 0))
                return keys.Length == 0 ? notes.TrimStart() : "Selected · " + keys + notes;
            string[] names = { "Balloons", "Archers", "Rage", "Heal" };
            return "Confirmed · " + string.Join(" · ", names.Select((name, i) =>
                charges[i] < 0 ? "" : name + " " + (charges[i] == 0 ? "—" : charges[i].ToString(CultureInfo.InvariantCulture)))
                .Where(s => s.Length > 0)) + (keys.Length > 0 ? Environment.NewLine + "Selected · " + keys : "") +
                notes;
        }
    }

    internal VillageRecord(Guid run, DateTime began, string profile)
    {
        this.run = run;
        this.began = began;
        this.profile = profile;
    }

    int lane, reserve, beforeRelease = -1, later = -1;
    long released = -1, elapsed;

    // Derived only from the selected run. The HUD emits increases, not a
    // heartbeat. Silence cannot establish a stall or credit a particular unit.
    internal string ReserveStatus
    {
        get
        {
            if (reserve == 0) return "";
            int changed = deployed - (stock - reserve);
            string label = $"Reserve · Entry {lane} · {changed}/{reserve} observed";
            if (released < 0) return label;
            if (beforeRelease < 0) return label + " · No prior meter reading";
            if (later < 0) return label + $" · Last meter at release {beforeRelease}%";
            return label + FormattableString.Invariant(
                $" · Meter {beforeRelease}% → {later}% · First rise seen {elapsed / 1000.0:0.0}s after release");
        }
    }

    internal static string Location => Path.Combine(Path.GetDirectoryName(PracticeRecord.Location), "private-villages.v2");

    internal void Observe(GameXUpdate update, long ms)
    {
        if (update.Kind is "phase" or "pulse" or "push" or "tracking" or "escort" or "reframe" or "framing" or "siege") return;
        // History retains a single verified Heal. Leave the primary
        // receipt intact and show any second observation in this session.
        if (update.Kind == "relief")
        {
            if (update.Numbers[1] == 1) charges[3] = 2;
            spellNote += Environment.NewLine + update.Text;
            return;
        }
        // The rolling review is live only. Keep the recorded packet compact.
        if (update.Kind == "survey" && update.Numbers.Length != 3) return;
        if (update.Kind == "shortcut")
        {
            int slot = update.Numbers[0] - 1;
            keyCodes[slot] = update.Numbers[update.Numbers.Length - 1];
            selections[slot]++;
            return;
        }
        if (update.Kind == "guard")
        {
            // Replace the watching message. Keep the decision visible with
            // its separate readback. Live observations stay outside history.
            if (update.Numbers.Length is 3 or 5)
            {
                if (update.Numbers[1] == 4) abilityPresses++;
                if (update.Numbers[1] == 5) dimmedCards++;
                abilityNote = Environment.NewLine + $"Ability presses {abilityPresses} · Cards dimmed {dimmedCards}" +
                    Environment.NewLine + update.Text;
                return;
            }
            if (abilityPresses > 0) return;
            if (update.Numbers[1] >= 5) abilityNote += Environment.NewLine + update.Text;
            else abilityNote = Environment.NewLine + update.Text;
            return;
        }
        if (update.Kind is "vanguard" or "follow")
        {
            // The release reason and subsequent observation belong together.
            // Neither is a charge, an attributed hit or a saved final score.
            if (update.Kind == "vanguard")
            {
                heroNote = Environment.NewLine + update.Text;
                if (update.Numbers[1] != 0)
                {
                    heroCards[VillageContract.FirstHero(airLine) - 1] = "Held";
                    lastSkipped = heroNote;
                }
            }
            else
            {
                heroOrders++;
                if (update.Numbers[1] > 0) observedHeroes++;
                heroCards[VillageContract.FirstHero(airLine) - 1] = update.Numbers[1] > 0 ? "Health" : "Sent";
                heroNote += Environment.NewLine + update.Text;
            }
            return;
        }
        // Only live health transitions count. An individual role has no
        // charge count and cannot be represented as a support card in history.
        if (update.Kind == "hero")
        {
            if (update.Numbers.Length == 3 && update.Numbers[2] != 0)
            {
                int slot = VillageContract.HeroSlot(airLine, update.Numbers[0]);
                keyCodes[slot] = update.Numbers[2];
                selections[slot]++;
            }
            if (update.Numbers[1] != 0) heroOrders++;
            else lastSkipped = Environment.NewLine + update.Text;
            if (update.Numbers[1] == 1) observedHeroes++;
            // Keep each outcome in HUD order, even after a later card changes.
            heroCards[update.Numbers[0] - 1] = update.Numbers[1] switch
            {
                1 => "Health",
                2 => "Sent",
                _ => "Held"
            };
            heroNote = Environment.NewLine + $"Hero orders {heroOrders}/4 · Health bars {observedHeroes}/4" +
                Environment.NewLine + string.Join(" · ", heroCards.Select((s, i) => $"{i + 1} {s}")) + lastSkipped;
            return;
        }
        void Add(string kind, int[] values) => frames.Add(ms.ToString(CultureInfo.InvariantCulture) + ":" + kind +
            (values.Length > 0 ? "," + string.Join(",", values.Select(n => n.ToString(CultureInfo.InvariantCulture))) : ""));
        // The reason belongs to the live attempt. Older readers expect
        // exactly two values per saved card. Never store a projected point.
        if (update.Kind == "aid" && update.Numbers.Length is 3 or 6)
        {
            if (update.Numbers.Length == 6) finishNote = Environment.NewLine + update.Text;
            else spellNote = Environment.NewLine + update.Text;
            Add("aid", new[] { update.Numbers[0], update.Numbers[1] });
        }
        // Keep the GX-34 detail live. History can replay a normal monitor
        // and can distinguish an incomplete formation by the missing pair.
        else if (update.Kind == "monitor") Add("monitor", Array.Empty<int>());
        else if (update.Kind == "flight" && update.Numbers.Length == 6)
        {
            // The profile identifies the policy. Keep the two live spread
            // counts out of the replay and preserve the original RV1 shape.
            airLine = true;
            Add("flight", update.Numbers.Take(4).ToArray());
        }
        else Add(update.Kind, update.Numbers);
        if (update.Kind == "approach") foreach (var row in update.Map) Add("line", row);
        switch (update.Kind)
        {
            case "navigation": navigation = update.Numbers[0]; break;
            case "campaign": campaign = true; break;
            case "army": case "onField":
                opened = update.Kind == "onField";
                stock = update.Numbers[0];
                break;
            case "survey": scanEntries = update.Numbers[1]; scanRoutes = 0; break;
            case "scanInfo": scanRoutes = update.Numbers[5]; break;
            case "label": unclear = true; break;
            case "approach":
                groups = update.Numbers[0];
                combinations = update.Numbers[2];
                break;
            case "flight":
                deck = update.Numbers[0];
                timing = update.Numbers[1];
                break;
            case "aid": charges[update.Numbers[0] - 1] = update.Numbers[1]; break;
            case "response":
                lane = update.Numbers[0];
                reserve = update.Numbers[1];
                break;
            case "deployed":
                unclear = false;
                deployed = update.Numbers[0];
                if (reserve > 0 && deployed == stock)
                {
                    beforeRelease = observed;
                    released = ms;
                }
                break;
            case "meter":
                observed = update.Numbers[0];
                if (released >= 0 && ms > released && beforeRelease >= 0 && later < 0 && observed > beforeRelease)
                {
                    later = observed;
                    elapsed = ms - released;
                }
                break;
            case "villageScore": stars = update.Numbers[0]; final = update.Numbers[1]; break;
        }
    }

    static string Encode(VillageRecord r) => EncodeRow(r, "RV2");

    static string EncodeRow(VillageRecord r, string format) =>
        FormattableString.Invariant($"{format} {r.run:N} {r.began.Ticks} {r.profile} {r.exit} ") + string.Join(";", r.frames);

    static int Number(string s)
    {
        if (!int.TryParse(s, NumberStyles.None, CultureInfo.InvariantCulture, out int n)) throw new InvalidDataException();
        return n;
    }

    static VillageRecord Decode(string line, bool legacy)
    {
        var p = line.Split(' ');
        string format = legacy ? "RV1" : "RV2";
        if (p.Length != 6 || p[0] != format || !Guid.TryParseExact(p[1], "N", out var id) || id == Guid.Empty ||
            !long.TryParse(p[2], NumberStyles.None, CultureInfo.InvariantCulture, out long ticks) || ticks <= 0 ||
            ticks > DateTime.MaxValue.Ticks || !Regex.IsMatch(p[3], "^[A-F0-9]{24}$")) throw new InvalidDataException();
        var record = new VillageRecord(id, new DateTime(ticks, DateTimeKind.Utc), p[3]) { exit = Number(p[4]) };
        if (record.exit > 99 || p[5].Length > 55000) throw new InvalidDataException();
        var check = new VillageContract();
        int last = 0;
        var events = p[5].Split(';');
        if (events.Length > 320) throw new InvalidDataException();
        foreach (var packet in events)
        {
            var fields = packet.Split(':');
            if (fields.Length != 2 || packet.Length > 170) throw new InvalidDataException();
            int ms = Number(fields[0]);
            var v = fields[1].Split(',');
            if (ms < last || ms > 430000 || v[0] is "done" or "blocked" ||
                record.exit != 0 && v[0] == "villageScore") throw new InvalidDataException();
            var update = check.Read(v[0], v.Skip(1).Select(Number).ToArray());
            if (legacy && (v[0] == "campaign" || v[0] == "aid" && update.Numbers[1] > 2))
                throw new InvalidDataException();
            if (update != null) record.Observe(update, ms);
            last = ms;
        }
        if (record.exit == 0) check.Read("done", Array.Empty<int>());
        if (EncodeRow(record, format) != line) throw new InvalidDataException();
        return record;
    }

    static List<VillageRecord> Read(string path) =>
        PracticeHistory.Read(path, Limit * 56000, Limit, row => Decode(row, false), r => r.run);

    // Campaign markers and six-unit escorts are outside the RV1 contract.
    // Leave the previous file intact for rollback. Never copy or re-save it.
    static List<VillageRecord> Recent(string path)
    {
        var current = Read(path);
        if (Path.GetFileName(path) != "private-villages.v2") return current;
        var earlier = PracticeHistory.Read(Path.ChangeExtension(path, "v1"), Limit * 56000, Limit,
            row => Decode(row, true), r => r.run);
        return current.Concat(earlier).OrderByDescending(r => r.began).Take(Limit).ToList();
    }

    // A changed profile starts a new comparison. Never feed an interrupted
    // run, inferred count, missing cast or live-only meter to the planner.
    internal static string CompletedAirRuns(string path, string expectedProfile) =>
        MatchedAirRuns(path, expectedProfile, false);

    internal static string MatchedAirRuns(string path, string expectedProfile, bool campaign)
    {
        try
        {
            return string.Join(";", Recent(path).Where(r =>
                r.campaign == campaign && r.profile == expectedProfile && r.exit == 0 && r.final >= 0 &&
                r.stock == r.deployed && !r.unclear && (r.deck & 15) == 15 && r.charges[2] == 1 &&
                r.charges[1] >= 0)
                .Select(r => FormattableString.Invariant($"{r.deck},{r.stock},{r.groups},{r.timing},{r.final}")));
        }
        catch (Exception ex) when (ex is IOException or InvalidDataException or UnauthorizedAccessException)
        {
            return "";
        }
    }

    internal void Save(string path, int issue)
    {
        exit = issue;
        if (issue != 0) frames.RemoveAll(s => s.Contains(":villageScore,"));
        if (frames.Count == 0) return;
        var recent = Read(path);
        if (recent.Any(e => e.run == run)) throw new InvalidDataException();
        recent.Insert(0, this);
        PracticeHistory.Publish(path, recent.Take(Limit).ToList(), Read, Encode);
    }

    internal static string Summary(string path)
    {
        var recent = Recent(path);
        if (recent.Count == 0) return "";
        return string.Join(Environment.NewLine, recent.Take(3).Select(r =>
        {
            string result = r.exit != 0 ? $"GX-{r.exit:00}" : r.final >= 0 ? $"{r.stars}/3 stars · {r.final}%" : "No final score";
            string hud = r.observed < 0 || r.final >= 0 ? "" : $" · Last seen {r.observed}%";
            string plan = r.combinations > 0 ? $"{r.combinations:N0} candidates · Confirmed drop {r.deployed}/{r.stock}" :
                r.exit switch
                {
                    26 when r.navigation == 1 => "Find a Match not confirmed",
                    26 when r.navigation == 2 => "My Army not confirmed after Find a Match",
                    26 => "Battle menu not confirmed",
                    27 => "Army not confirmed",
                    28 => "Field reader unavailable",
                    31 => "Troop counter unreadable",
                    38 => "Fresh field not confirmed",
                    40 => "Single Player not visible",
                    41 => "No available marker",
                    42 => "Map selection not confirmed",
                    43 => "Solo field not visible",
                    >= 44 and <= 48 => VillageContract.ArmyIssue(r.exit, false),
                    94 => "Controller stopped",
                    _ => "No plan"
                };
            if (r.exit == 30 && r.combinations == 0 && r.scanEntries >= 0)
                plan = r.scanEntries == 0 ? "No exterior entry" : r.scanRoutes == 0
                    ? $"{r.scanEntries} entries · Awaiting stable scans"
                    : $"{r.scanEntries} entries · {r.scanRoutes:N0} candidates · No confirmed formation";
            if (r.campaign) plan = "Random goblins · " + plan;
            else if (r.opened) plan = "Current field · " + plan;
            if (r.unclear) plan += " · Count uncertain";
            if (r.exit == 0 && (r.deck & 7) == 7 && r.charges[1] < 0) plan += " · Support incomplete";
            string response = r.reserve == 0 ? "" : Environment.NewLine + r.ReserveStatus;
            string support = r.SupportStatus == "" ? "" : Environment.NewLine + r.SupportStatus;
            return $"{r.began.ToLocalTime():dd MMM, HH:mm}   {plan} · {result}{hud}{response}{support}";
        }));
    }
}
