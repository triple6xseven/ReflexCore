using System;
using System.IO;
using System.Linq;

namespace ReflexCore.Studio;

// A single private simulation, never an exercise or a Bridge replay.
// The UI receives only the diagram and measurements. It cannot issue an input
// from this channel. A sent command does not advance the observed count.
internal sealed class VillageContract
{
    internal static bool ValidScore(int stars, int damage) =>
        stars is >= 0 and <= 3 && damage is >= 0 and <= 100 && (stars == 3) == (damage == 100) &&
        (damage < 50 || stars > 0) && (stars < 2 || damage >= 50) && (stars == 0 || damage > 0);

    int navigation, stock, spent, reserve, groups, rows, selected, damage = -1, support;
    int[][] diagram;
    int[] header;
    bool searching, ready, revised, watching, final;
    string panel;
    bool reconnecting, resumed, campaign;
    int air, reported, pulses;
    int tracking, nextHero, lastSwitch = -1;
    int vanguardLane, followLane, finishMode;
    bool assessed, canRedirect, heroFirst, armyFirst;
    int lastArmyEntry = 1;
    int escortMeter = -1;
    int abilityLane, reinforcement;
    bool checkingAbility, pressedAbility, groupedWatch;
    int eligiblePowers, pendingPower;
    bool airLine, reframed, secondHeal;
    Area firstHeal;
    bool LineSupport => assessed && spent == stock && vanguardLane == 0 &&
        followLane == 0 && (reported & (4 | 16)) == 0;
    int scannedSites, scannedRoutes, scanIssue;
    static string SurveyReason(int issue) => issue switch
    {
        1 => "Checking the field across three scans",
        2 => "Matching the leading card to its slot",
        3 => "Looking for repeated landing points",
        4 => "Waiting for a complete troop allocation",
        5 => "The entry or formation changed on the last scan",
        _ => throw new InvalidDataException()
    };
    static readonly int[] StandardOrder = { 2, 1, 4, 3 };
    static readonly int[] SupportFirst = { 4, 2, 1, 3 };
    int[] HeroOrder => airLine ? SupportFirst : StandardOrder;
    internal static int FirstHero(bool line) => (line ? SupportFirst : StandardOrder)[0];
    internal static int HeroSlot(bool line, int number) => 5 + Array.IndexOf(line ? SupportFirst : StandardOrder, number);

    // Live overlay only. A reduced card count proves consumption. It
    // cannot establish pixel coverage, buffs, healing or damage credit.
    internal sealed class Area
    {
        internal readonly int Role, X, Y, Radius;
        readonly long received = System.Diagnostics.Stopwatch.GetTimestamp();
        readonly int remaining;
        internal Area(int[] v)
        {
            Role = v[0];
            X = v[2];
            Y = v[3];
            Radius = v[4];
            remaining = 1000 * v[6] - v[5];
        }
        internal bool Separate(int x, int y)
        {
            int dx = 3 * (x - X), dy = 4 * (y - Y), r = Radius == 0 ? 130 : Radius;
            return dx * dx + dy * dy > 36 * r * r;
        }
        internal int Seconds(long now) => (int)Math.Max(0, Math.Ceiling(remaining / 1000.0 -
            Math.Max(0, now - received) / (double)System.Diagnostics.Stopwatch.Frequency));
        internal string Label(long now) => (Role == 3 ? "Rage" : "Heal") + $" {Seconds(now)}s" +
            (Radius == 0 ? " (zoom unknown)" : "");
    }
    int changes;
    readonly GameXAction? request;
    // Live, explicit requests only. A sent command never advances a verified counter.
    internal int Assault { get; set; }
    internal int Engine { get; set; }
    bool estimated, targeting, switched, inventoried, checkedHand;
    int zoomAttempts;
    bool cameraStill, reportedGround;
    int issued, confirmed, edgeSource, visibleCount, observedTroops;
    string powerSummary = "";
    long slots, singles;
    bool siege;
    static readonly string[] Orders = {
        "", "Main wave", "Siege", "Support hero", "Hero", "Hero", "Hero", "Escort",
        "Fourth troop", "Archers", "Spell 1", "Spell 2", "Spell 3", "Spell 4",
        "Spell 5", "Spell 6", "Hero abilities", "Remaining army", "Wing spell"
    };

    // History replays both routes. A live owner accepts only its requested route.
    internal VillageContract(GameXAction? request = null) => this.request = request;

    // Only the ordinary pre-search review and Scan only can report these
    // failures. No raw captions or images enter the local numeric history.
    internal static string ArmyIssue(int code, bool hint)
    {
        var (reason, action) = code switch
        {
            44 => ("My Army changed", "Keep My Army and its green Attack button visible."),
            45 => ("Troop count unclear", "Wait for the first troop count to settle, then use Scan only on My Army."),
            46 => ("Leading troop or count changed", "Let the cards settle, then use Scan only."),
            47 => ("Army readers disagree", "Check the leading stack or use Experimental for a different lineup."),
            48 => ("No fresh army frame", "Keep the emulator open at a stable size and retry Scan only."),
            _ => throw new InvalidDataException()
        };
        return hint ? $"{reason}. {action}" : reason;
    }

    // A measured hand may switch from numbered cards to support only once,
    // after the inventory check. Five individual cards must have had one
    // order each. No spell slot may already have been used as a troop.
    bool CanTargetSupport(int troops)
    {
        if (!inventoried || troops is not (3 or 4) || visibleCount - troops - 5 is not (5 or 6)) return false;
        int first = Orders.Length + troops;
        return ((singles >> first) & 31) == 31 && (slots >> (first + 5)) == 0;
    }

    bool VisibleOrder(int[] v)
    {
        if (observedTroops == 0)
            return !inventoried && (slots & (1L << 17)) == 0 &&
                (v[0] >= Orders.Length || v[0] == 17 && issued > 0);
        if (v[0] == 16) return true; // Validated for both hand layouts by ValidOrder.
        return v[0] >= 10 && v[0] < 10 + visibleCount - observedTroops - 5;
    }

    // A legacy three-number packet reports presses only. A zero also
    // covers missing readback on newer controllers, never a proven miss.
    internal static string AbilityEvidence(int changes) =>
        changes == 0 ? "effect unverified" : $"{changes} dimmed with health visible";

    bool ValidOrder(int[] v)
    {
        if (v.Length is not (3 or 4) || v[0] < 1 || v[0] >= Orders.Length + visibleCount ||
            v[1] is < 1 or > 60 || v[2] < 0 || v[2] > v[1]) return false;
        if (v[0] != 16) return v.Length == 3;
        if (v[1] > 4) return false;
        if (v.Length == 3) return v[2] == 0; // Older controllers report presses only.
        // Mask bits are press ordinals in this batch, never character identities.
        if (!inventoried || !targeting || v[3] <= 0 || v[3] >= (1 << v[1])) return false;
        int seen = 0;
        for (int mask = v[3]; mask != 0; mask &= mask - 1) seen++;
        return seen == v[2];
    }

    // Roles 1..6 are lead, escort, cleanup, boost, heal and hero. An old
    // controller can only report the first three matching number keys.
    readonly int[] keyByRole = new int[9];
    static bool SupportedKey(int key) => key is >= 1 and <= 3 ||
        (key is >= 'A' and <= 'Z' && "QWERASDFGH".IndexOf((char)key) >= 0);
    internal static string KeyName(int key) => key <= 3 ? key.ToString() : ((char)key).ToString();

    bool ConfirmSelection(int[] v)
    {
        if (v.Length is not (1 or 2) || v[0] is < 1 or > 6) return false;
        int role = v[0], key = v[v.Length - 1];
        if (v.Length == 1 && role > 3 || v.Length == 2 && role == key && role <= 3) return false;
        if (!SupportedKey(key)) return false;
        int prior = keyByRole[role - 1];
        if (prior != 0 ? prior != key || role != 1 : keyByRole.Contains(key)) return false;
        int bit = 1 << (role - 1);
        if (role <= 5 && ((air & bit) == 0 || (reported & bit) != 0)) return false;
        bool valid = role switch
        {
            1 => spent < stock && spent != lastSwitch,
            2 => airLine ? LineSupport : spent < stock,
            3 => assessed && spent == stock && vanguardLane == 0,
            4 => airLine ? LineSupport : !assessed,
            5 => assessed && spent == stock && (reported & 4) == 0,
            6 => vanguardLane > 0 && (heroFirst || (reported & 16) != 0) && (reported & 4) == 0 &&
                (escortMeter < 0 || damage > escortMeter && damage < 100),
            _ => false
        };
        if (!valid) return false;
        if (role == 1) lastSwitch = spent;
        keyByRole[role - 1] = key;
        return true;
    }

    // Slots run left to right. A bit represents a dim stack or an observed
    // actor bar. Neither is evidence that a specific command caused damage.
    static string Hand(int troops, int spellCount, int seen, int unclear)
    {
        int spells = troops + 5;
        int Count(int first, int length) =>
            Enumerable.Range(first, length).Count(i => (seen & (1 << i)) != 0);
        string Name(int i) => i < troops ? $"T{i + 1}" : i == troops ? "Siege" :
            i < spells ? $"H{i - troops}" : $"S{i - spells + 1}";
        string List(int bits, string label)
        {
            if (bits == 0) return "";
            var names = Enumerable.Range(0, spells + spellCount).Where(i => (bits & (1 << i)) != 0).Select(Name);
            return "\n" + label + " · " + string.Join(" ", names);
        }

        int bright = ((1 << (spells + spellCount)) - 1) & ~(seen | unclear);
        return $"Empty · Troops {Count(0, troops)}/{troops} · Spells {Count(spells, spellCount)}/{spellCount}" +
            $"\nBars seen · Siege {Count(troops, 1)}/1 · Heroes {Count(troops + 1, 4)}/4" +
            List(bright, "Still lit") + List(unclear, "Unclear");
    }

    internal GameXUpdate Read(string kind, int[] v)
    {
        bool Args(params int[] max) => v.Length == max.Length && !v.Where((n, i) => n < 0 || n > max[i]).Any();
        GameXUpdate Event(string text, VillageOutcome outcome = VillageOutcome.None) =>
            new() { Kind = kind, Text = text, Numbers = v, VillageResult = outcome };
        if (kind == "blocked" && request == GameXAction.Random && Assault == 0 && !searching &&
            !reconnecting && Args(48) && v[0] >= 44 && (stock == 0 || v[0] is 44 or 48))
            return Event(ArmyIssue(v[0], true));
        if (kind == "blocked" && (Args(39) || request == GameXAction.Goblins && Args(43)))
        {
            if (v[0] == 0) v[0] = 94;
            return Event(v[0] switch
            {
                1 => "Select the private simulator window again.",
                2 or 22 => "Reconnect to the enrolled private simulation first.",
                4 => "Restore the simulator window and keep the field visible.",
                5 => "Control released after a stop or window change.",
                17 => "The enrolled emulator changed. Check the private profile.",
                20 or 21 => "The private session is idle. Reconnect and verify the home screen.",
                26 when navigation == 1 => "Find a Match not confirmed. Close any notice over Battle or open My Army and try Random village again.",
                26 when navigation == 2 => "Find a Match sent. Keep My Army and its green Attack button visible, then try Random village again.",
                26 => "Show Battle with Find a Match on the left, or open My Army. On a field, use Fight here.",
                27 when Assault != 0 => "The army review changed. Show My Army with its green Attack button.",
                27 when request == GameXAction.Random && !searching && stock > 0 =>
                    $"Lead count confirmed ({stock}). Keep My Army and its green Attack button visible, then retry.",
                27 => "Army or lead count unclear. Leave My Army open with all cards visible. Experimental can read other loadouts on the field.",
                28 => "The private village reader is missing or changed.",
                29 => "Search timed out. If a fresh field appears, choose Fight here.",
                30 when scanIssue > 0 => SurveyReason(scanIssue) + " · Keep the field still and retry Fight here.",
                30 when scannedRoutes > 0 => $"Compared {scannedRoutes:N0} routes. No stable formation yet. Retry Fight here.",
                30 when scannedSites > 0 => $"Found {scannedSites} entries. Waiting for the same field and army across scans.",
                30 when cameraStill => "The camera did not move. Zoom out one step in the game and use Fight here.",
                30 when zoomAttempts > 0 => $"No clear entry after {zoomAttempts} zoom steps. Show the outside edge and use Fight here.",
                30 => "No clear entry outside the red boundary. Show the troop bar and the edges, then use Fight here.",
                31 => "Cannot read the main troop count. Keep the full troop bar in view and retry Fight here.",
                32 when armyFirst && spent == stock => "Hero readback stopped. Control released without retrying the order.",
                32 => "The stack selection was not visible. No further input sent.",
                33 => spent > 0 ? $"Last confirmed count {stock - spent} of {stock}. The next drop was unclear. Control released." :
                    "Could not confirm a drop after deployment. Control released without repeating the order.",
                34 => "Lost the original field or HUD. Control released without retrying the order.",
                35 => "Control window expired. Check the battle in the simulator.",
                36 => "The simulator did not confirm the requested menu.",
                37 => "The private field reader stopped before the next observation.",
                38 when Assault != 0 && request == GameXAction.Here =>
                    "A partial army is OK. Show the troop bar and red battle button. Hero icons can obscure the bar on older controllers.",
                38 when Assault != 0 => "Could not see the battle controls. Keep the troop bar and the field visible.",
                38 => "Open a fresh private field with the full troop bar and either Next or 0% damage. No timer needed for single player.",
                39 => "Result observation was interrupted after control was released. No final score confirmed.",
                40 => "Open home or Single Player. Random goblins cannot enter an ordinary match.",
                41 => "No clear orange marker. Scroll the Single Player map to show another target.",
                42 => "Could not confirm Attack under the selected marker. No second tap sent.",
                43 => "Waiting for a fresh solo field timed out. If open at 0%, choose Fight here.",
                _ => "Private village check stopped. Check the window and profile."
            });
        }
        if ((final || panel != null) && kind != "done" || diagram != null && kind != "line") throw new InvalidDataException();
        if (kind == "panelScore" && watching && Assault != 0 && Args(3, 100, 100) &&
            v[2] == damage && v[1] < damage && ValidScore(v[0], v[1]))
        {
            panel = $"Final panel  ·  {v[1]}%  ·  {v[0]}/3 stars";
            return Event(panel);
        }
        if (watching && kind is not ("meter" or "pulse" or "villageScore" or "done")) throw new InvalidDataException();
        if (Assault != 0 && (request == null || kind is not ("reconnect" or "resumed" or "campaign" or "navigation" or
            "army" or "onField" or "search" or "assault" or "line" or "estimate" or "recovery" or "pocket" or "sectors" or "hand" or "order" or "meter" or "monitor" or "pulse" or "villageScore" or "done" or "framing" or "ground")))
            throw new InvalidDataException();
        if (kind == "reframe" && request != null && airLine && ready && !reframed && Args())
        {
            reframed = true;
            return Event("Camera shift · Realigned to the original field");
        }
        if (checkingAbility && kind is not ("guard" or "meter")) throw new InvalidDataException();
        if (followLane != 0 && kind is not ("meter" or "follow")) throw new InvalidDataException();
        if (heroFirst && kind is not ("meter" or "vanguard") &&
            !(kind == "shortcut" && v.Length == 2 && v[0] == 6)) throw new InvalidDataException();
        if (vanguardLane != 0 && (kind == "monitor" || kind == "aid" && v.Length > 0 && v[0] == 2))
            throw new InvalidDataException();
        // A live full line owns the lead until it reaches zero. Old RV1
        // histories have no width fields and retain their original order.
        if (airLine && kind is ("aid" or "tracking") && v.Length > 0 && v[0] is 1 or 3 && !LineSupport)
            throw new InvalidDataException();
        if (reconnecting && kind != "resumed") throw new InvalidDataException();
        switch (kind)
        {
            case "reconnect" when request != GameXAction.Here && !campaign && !resumed && stock == 0 && navigation == 0 && Args():
                reconnecting = true;
                return Event("Reconnecting to the private simulator…");
            case "resumed" when reconnecting && Args():
                reconnecting = false;
                resumed = true;
                return Event("Connection restored. Checking the current screen…");
            case "campaign" when request is (null or GameXAction.Goblins) && !campaign && navigation == 0 &&
                stock == 0 && Args(12, 12) && v[1] > 0 && v[1] <= v[0]:
                campaign = true;
                return Event($"Single Player  ·  Target {v[1]} of {v[0]} visible markers  ·  Checking Attack");
            case "navigation" when request is (null or GameXAction.Random) && !campaign && stock == 0 && Args(2) && v[0] > navigation:
                navigation = v[0];
                return Event(navigation == 1 ? "Checking the ordinary Battle card…" : "Looking for My Army…");
            case "onField" when request != GameXAction.Random && stock == 0 && navigation == 0 &&
                (campaign || !resumed && request != GameXAction.Goblins) &&
                !searching && Args(60) && (v[0] >= 2 || Assault != 0 && v[0] == 0):
                stock = v[0];
                searching = true;
                if (Assault != 0) return Event("Reading the available cards on this field");
                return Event($"Current field  ·  {stock} units in the leading stack");
            case "army" when !searching && request is (null or GameXAction.Random) && !campaign && stock == 0 && Args(60) && v[0] >= 2:
                stock = v[0];
                return Event($"Army checked  ·  {stock} units in the leading stack");
            case "search" when !searching && (stock > 0 || Assault != 0 && request == GameXAction.Random) && Args():
                searching = true;
                return Event("Looking for a new village in the private simulation…");
            case "framing" when request != null && searching && !ready && !cameraStill &&
                Args(4, 1) && v[0] == zoomAttempts + 1:
                zoomAttempts = v[0];
                cameraStill = v[1] == 0;
                scannedSites = scannedRoutes = scanIssue = 0;
                return Event(cameraStill ? "No camera movement detected · Checking the current view" :
                    $"Zoom step {zoomAttempts}/4 · Reading the new boundary");
            case "survey" when searching && !ready && Args(5) && v[0] > 0 && scannedSites > 0:
                scanIssue = v[0];
                return Event(SurveyReason(scanIssue));
            case "survey" when request == GameXAction.Random && searching && !ready &&
                Args(6, 6) && v[0] > 0 && v[0] <= v[1]:
                scanIssue = 0;
                return Event($"Comparing routes  ·  Same main entry in {v[0]}/{v[1]} recent scans");
            case "survey" when searching && !ready && Args(4, 64, 60):
                scannedSites = v[1];
                scanIssue = scannedRoutes = 0;
                return Event($"Reading the field  ·  Zoom steps {v[0]}  ·  {v[1]} entries  ·  Stack {(v[2] == 0 ? "—" : v[2].ToString())}");
            case "scanInfo" when searching && !ready && Args(90, 440, 260, 255, 100, 1000000):
                scannedRoutes = v[5];
                return Event($"Field  ·  {v[1]} boundary rows  ·  {v[0]} px card spacing  ·  {v[5]:N0} candidates");
            case "assault" when Assault is 1 or 2 && searching && !ready &&
                (Args(2, 64, 60, 500000, 2) || Args(2, 7, 60, 500000, 1, 64 * 63) && v[5] > 0) &&
                v[0] == Assault && v[1] > 0 && v[2] > 0 && v[3] > 0:
                groups = 1;
                edgeSource = v[4];
                header = new[] { groups, v[1], v.Length == 6 ? v[5] : 0, v[3], 0, v[2] };
                diagram = new int[16][];
                return null;
            case "approach" when searching && !ready && Args(3, 64, 1000000, 500000, 59, 60) &&
                v[0] > 0 && v[1] >= v[0] && v[2] > 0 && v[3] > 0 && v[4] + v[0] <= stock && v[5] == stock:
                header = v;
                groups = v[0];
                reserve = v[4];
                diagram = new int[16][];
                return null;
            case "line" when diagram != null && Args(15, 0x3fffffff, 0x3fffffff, 0x3fffffff, 0x3fffffff)
                && v[0] == rows && (v[4] & ~v[3]) == 0:
                for (int mask = v[4]; mask != 0; mask &= mask - 1) selected++;
                diagram[rows++] = v;
                if (rows < diagram.Length) return null;
                if (selected != groups || Assault == 0 && (!diagram.Any(r => r[1] != 0) || !diagram.Any(r => r[2] != 0)))
                    throw new InvalidDataException();
                ready = true;
                var board = new GameXUpdate { Kind = "approach", Numbers = header, Map = diagram,
                    Text = $"Rust  ·  Entry groups {groups}  ·  {stock - reserve} opening units  ·  {reserve} in reserve" };
                if (Assault != 0)
                {
                    var route = edgeSource switch { 0 => "Observed edge", 1 => "Projected edge", _ => "Estimated edge" };
                    board.Text = $"Live cards · {(Assault == 1 ? "Wide line" : "Focused push")} · {route}";
                }
                diagram = null;
                return board;
            case "estimate" when Assault != 0 && ready && issued == 0 && !estimated &&
                Args(2, 26) && v[0] == 2 && v[1] > 0 && v[1] == header[5]:
                visibleCount = v[1];
                estimated = true;
                return Event(visibleCount == 1
                    ? "One troop card · Using the field boundary"
                    : $"Different army · {visibleCount} visible cards · Using the field boundary");
            case "estimate" when Assault != 0 && ready && issued == 0 && !estimated && Args(1, 4):
                estimated = true;
                return Event(v[0] == 1
                    ? "Army not recognized · Trying visible cards outside the boundary"
                    : $"Army bar located · Zoom steps {v[1]} · No reserve");
            case "recovery" when Assault != 0 && ready && issued > 0 && !switched && !targeting && Args(16, 1):
                switched = true;
                return Event($"Alternate probes {v[0]} · " + (v[1] == 1 ? "Stack drop observed" : "Trying alternate sides"));
            case "pocket" when Assault != 0 && ready && !watching && !targeting && !inventoried &&
                (visibleCount == 0 ? Args(60, 60, 9) :
                    issued > 0 && Args(visibleCount * 60, visibleCount * 60, visibleCount)):
                inventoried = true;
                return Event($"Army check · {v[0]} before retry · {v[1]} left" +
                    (v[2] > 0 ? $" · {v[2]} unreadable" : ""));
            case "sectors" when Assault != 0 && ready && !targeting &&
                    (Args(4, 9999, 5) || Args(4, 9999, 5, 4) && CanTargetSupport(v[3])) && v[2] > 0 &&
                    (Engine < 2 ? v[0] == 0 && v[1] == 0 : v[0] == Engine || v[0] is 1 or 4):
                targeting = true;
                if (v.Length == 4) observedTroops = v[3];
                string method = v[0] switch
                {
                    1 => "CLIP unavailable · Rust fallback",
                    2 => "Local CLIP",
                    3 => "Rust + local CLIP",
                    4 => "CLIP timeout · Rust fallback",
                    _ => "Rust movement"
                };
                return Event((observedTroops > 0 ? "Five active bars · " : "") +
                    $"{method} · Sector {v[2]}/5" + (v[1] > 0 ? $" · {v[1]} ms" : ""));
            case "hand" when Assault != 0 && ready && issued > 0 && inventoried && targeting && !checkedHand &&
                Args(4, 6, 32767, 32767) && v[0] >= 3 && v[1] >= 5 &&
                (visibleCount == 0 ? v[0] + v[1] >= 9 :
                    v[0] == observedTroops && v[0] + v[1] + 5 == visibleCount) &&
                (v[2] | v[3]) < (1 << (v[0] + v[1] + 5)) && (v[2] & v[3]) == 0:
                checkedHand = true;
                return Event(Hand(v[0], v[1], v[2], v[3]) + powerSummary + $"\n{issued} commands sent · {confirmed} immediate changes");
            case "ground" when Assault != 0 && ready && issued > 0 && !reportedGround && header[1] <= 7 &&
                Args(127, 127) && (v[0] | v[1]) > 0 && (v[0] | v[1]) < (1 << header[1]):
                reportedGround = true;
                int Sites(int bits) => Enumerable.Range(0, header[1]).Count(i => (bits & (1 << i)) != 0);
                return Event($"Entries · {Sites(v[0])} skipped near red · {Sites(v[1])} retired after unchanged counts");
            case "order" when Assault != 0 && ready && !watching && !checkedHand && !reportedGround && ValidOrder(v) &&
                (visibleCount == 0 || VisibleOrder(v)) &&
                (slots & (1L << v[0])) == 0 && issued + v[1] <= 70 &&
                (v[0] != 17 || !inventoried && !targeting) && (v[0] != 18 || targeting && v[1] == 1):
                slots |= 1L << v[0];
                if (v[1] == 1) singles |= 1L << v[0];
                issued += v[1];
                confirmed += v[2];
                if (v[0] == 16)
                {
                    powerSummary = $"\nAbilities · {v[1]} sent · {AbilityEvidence(v[2])}";
                    return Event(powerSummary.TrimStart());
                }
                string order = v[0] < Orders.Length ? Orders[v[0]] : $"Card {v[0] - Orders.Length + 1}/{visibleCount}";
                return Event($"{order} · {v[1]} sent · {v[2]} observed  |  Total {issued} sent · {confirmed} observed");
            case "siege" when request != null && ready && !watching && airLine && spent == stock && !siege && Args(2):
                siege = true;
                return Event(v[0] switch { 2 => "Siege · Deployment observed", 1 => "Siege · Order sent", _ => "Siege · Card unavailable" });
            case "flight" when ready && !watching && spent == 0 && changes == 0 && air == 0 &&
                stock >= 8 && (Args(31, 1, 96, 96) ||
                    request != null && reserve == 0 && Args(31, 1, 96, 96, 9, 9) &&
                    (stock == 17 && v[0] == 31 || stock == 8 && v[0] is 7 or 15) &&
                    v[4] <= stock && v[4] >= groups && v[4] <= header[1] && v[5] <= v[4]) &&
                (v[0] & 7) == 7 && v[2] + v[3] <= 96 &&
                ((v[0] & 8) != 0 || v[1] + v[2] + v[3] == 0):
                air = v[0];
                var timing = (air & 8) == 0 ? "No boost identified" :
                    (v[1] == 0 ? "Early boost" : "Later boost") + $" · {v[2] + v[3]} comparable results";
                airLine = v.Length == 6;
                if (!airLine) return Event($"Air formation · {timing}");
                string spread = v[4] == 1 ? "Only one clear landing" : $"Air line · {v[4]} landing points";
                var boost = (air & 8) == 0 ? timing : v[1] == 0 ? "Boost before balloons" : "Boost after balloons";
                return Event($"{spread} · {v[5]} possible first targets · {boost}");
            // Live card selection only. No stock or plan change until
            // the normal deployment / charge readback arrives.
            case "shortcut" when request != null && ready && !watching && air != 0 &&
                spent > 0 && changes == 0 && ConfirmSelection(v):
                string card = v[0] switch
                {
                    1 => "Lead", 2 => "Balloons", 3 => "Archers", 4 => "Rage", 5 => "Heal", _ => "Hero"
                };
                return Event($"Key {KeyName(v[v.Length - 1])} · {card} selected");
            case "tracking" when request != null && ready && !watching && spent > 0 && changes == 0 &&
                Args(4) && v[0] >= 3 && (air & (1 << v[0])) != 0 && ((tracking | reported) & (1 << v[0])) == 0:
                tracking |= 1 << v[0];
                return Event((v[0] == 3 ? "Rage" : "Heal") + " · Rechecking moving groups before casting");
            // The formation reuses the last confirmed entry. This event
            // asserts neither a rising damage meter nor a motion estimate.
            case "push" when request != null && ready && !watching && !assessed && spent == stock &&
                changes == 0 && (air == 31 || airLine && air is 7 or 15) && ((tracking | reported) & 20) == 0 &&
                Args(groups, 0, 5) && v[2] == (airLine ? 5 : 4) && v[0] == lastArmyEntry:
                assessed = armyFirst = heroFirst = true;
                vanguardLane = v[0];
                return Event(airLine ? "Full wave deployed · Support hero first at the center" :
                    $"Army deployed · Heroes next at entry {v[0]}");
            case "push" when request != null && ready && !watching && !assessed && spent == stock &&
                changes == 0 && air != 0 && Args(groups, 2, 3) && (!airLine || v[2] == 0) &&
                (v[2] != 3 || v[1] == 1 && ((tracking | reported) & 16) == 0) &&
                (v[1] == 0 ? v[0] == 0 && v[2] == 0 :
                    v[0] > 0 && damage >= 0 && (v[1] == 1 ? damage > 0 : groups > 1) &&
                    (v[2] == 0 || air == 31)):
                assessed = true;
                // Version 1 receipts are still readable from the previous signed controller.
                nextHero = v[2] == 1 ? 1 : 0;
                heroFirst = v[2] == 3;
                vanguardLane = v[2] >= 2 ? v[0] : 0;
                canRedirect = !heroFirst && vanguardLane > 0 && v[1] == 1;
                string hold = v[2] == 0 ? " · Hero group unconfirmed, hold" :
                    heroFirst ? " · Cover now, check hero before healing" : "";
                return Event(v[1] switch
                {
                    1 => $"Damage rising · Active group at entry {v[0]}" + hold,
                    2 => $"Damage flat · Check flank at entry {v[0]}" + hold,
                    _ => "No stable front · Hold heroes"
                });
            // A wait cannot reopen a selected card. The next selection needs
            // another confirmed meter rise after the observation began.
            case "escort" when request != null && !watching && canRedirect && vanguardLane > 0 &&
                (reported & 16) != 0 && keyByRole[5] == 0 && escortMeter < 0 && damage < 100 &&
                Args(groups) && v[0] == vanguardLane:
                escortMeter = damage;
                return Event($"Entry {v[0]} · Waiting for fresh cover behind the wave");
            case "vanguard" when request != null && !watching && vanguardLane > 0 &&
                (heroFirst || (reported & 16) != 0) && (reported & 4) == 0 &&
                (Args(groups, 11) && v[0] == vanguardLane ||
                 Args(groups, 16, groups) && v[2] == vanguardLane && v[0] > 0 &&
                 (v[0] == vanguardLane ? v[1] > 11 : canRedirect)):
                if (airLine && v[1] == 0 && keyByRole[5] == 0) throw new InvalidDataException();
                if (escortMeter >= 0 && v[1] == 0 && (keyByRole[5] == 0 || damage <= escortMeter || damage >= 100))
                    throw new InvalidDataException();
                string approach = v[0] != vanguardLane
                    ? $"Entry {v[2]} → {v[0]} · Clearer route"
                    : $"Entry {v[0]}";
                vanguardLane = 0;
                heroFirst = false;
                if (v[1] == 0)
                {
                    followLane = v[0];
                    return Event(armyFirst ? $"Hero order · {approach} · Behind the army" :
                        $"Hero order · {approach} · Quiet edge, motion inside");
                }
                // An isolated portrait hold in the army-first sequence
                // leaves the next card available, never the lead's power.
                if (armyFirst && (v[1] is 13 or 14 or 15 || airLine && v[1] == 11)) reinforcement = 1;
                return Event($"Hero held · {approach} · " + (v[1] switch
                {
                    1 => "Portrait or readiness unclear",
                    2 => "Health already visible",
                    3 => "No sustained motion inside",
                    4 => "Boundary too active",
                    5 => "Weak movement beyond the boundary",
                    6 => "Group too far ahead",
                    7 => "Approach changed",
                    8 => "Selection unclear · No retry",
                    9 => "Time or input limit",
                    10 => "Dimmed card with health · No ability input",
                    11 when airLine => "Mode shortcut unclear",
                    12 => "Neighboring cards no longer match",
                    13 => "Tracked portrait changed",
                    14 => "Possible short health bar",
                    15 => "Selection outline unclear",
                    16 => "Cannot isolate one ready card",
                    _ => "Damage reading unstable"
                }));
            case "follow" when request != null && !watching && followLane > 0 &&
                Args(groups, 4, 1) && v[0] == followLane && (v[1] != 0 || v[2] == 0):
                finishMode = v[1] switch { 0 => 7, 2 => followLane, 4 => 3 + followLane, _ => 0 };
                abilityLane = v[1] > 0 && v[2] == 0 ? followLane : 0;
                reinforcement = armyFirst || abilityLane != 0 && v[1] != 4 ? 1 : 0;
                if (abilityLane != 0) eligiblePowers = 1 << HeroOrder[0];
                followLane = 0;
                return Event((v[1] switch
                {
                    0 => "No confirmed health bar · No retry",
                    1 => armyFirst ? "Hero deployed · Health bar confirmed" : "Health appeared · Movement unclear",
                    2 => "Health appeared · Activity moved deeper",
                    3 => "Health appeared · No further advance seen",
                    _ => "Health appeared · Motion fell back"
                }) + (v[2] == 1 ? " · Card dimmed" : ""));
            // The final field on each group press/readback is the bound
            // portrait position. A later receipt cannot borrow another bar.
            case "guard" when request != null && abilityLane > 0 && checkingAbility &&
                !watching && !pressedAbility && (reported & 4) != 0 && (Args(groups, 4, 46, 46, 4) || Args(groups, 6, 4)) &&
                v[0] == abilityLane:
                int slot = v[v.Length - 1];
                int bit = 1 << slot;
                if (v.Length == 5 && v[1] == 4 && pendingPower == 0 &&
                    (eligiblePowers & bit) != 0 && v[2] >= 24 && v[3] >= 16 && 4 * v[3] <= 3 * v[2])
                {
                    pendingPower = slot;
                    groupedWatch = true;
                    eligiblePowers &= ~bit;
                    return Event($"Hero {slot} · Health {v[2]} → {v[3]} px · Ability pressed");
                }
                if (v.Length != 3 || v[1] is not (5 or 6) || pendingPower == 0 || slot != pendingPower)
                    throw new InvalidDataException();
                pendingPower = 0;
                if (v[1] == 6) eligiblePowers = 0;
                return Event($"Hero {slot} · " + (v[1] == 5 ? "Card dimmed with health visible" : "Effect unclear, no retry"));
            // The live owner has already placed this hero, checked health
            // and closed the last pair. A press never implies a power fired.
            case "guard" when request != null && abilityLane > 0 && !watching && pendingPower == 0 &&
                (reported & 4) != 0 && (Args(groups, 6) || Args(groups, 4, 46, 46)) &&
                v[0] == abilityLane && (v.Length == 4) == (v[1] == 4):
                if (v[1] == 0 && !checkingAbility)
                {
                    checkingAbility = true;
                    return Event($"Entry {v[0]} · Watching hero health");
                }
                if (!checkingAbility || pressedAbility != (v[1] >= 5) || groupedWatch && v[1] >= 4)
                    throw new InvalidDataException();
                if (v[1] == 4 && (eligiblePowers & (1 << HeroOrder[0])) != 0 &&
                    v[2] >= 24 && v[3] >= 16 && 4 * v[3] <= 3 * v[2])
                {
                    pressedAbility = true;
                    return Event($"Health strip {v[2]} → {v[3]} px · Ability pressed once");
                }
                string result = v[1] switch
                {
                    1 => "Ability held · Watch ended",
                    2 => "Ability held · Unclear health or portrait",
                    3 => "Ability held · Card already dimmed",
                    5 => "After press · Card dimmed with health visible",
                    6 => "After press · Effect unclear, no retry",
                    _ => throw new InvalidDataException()
                };
                checkingAbility = false;
                abilityLane = 0;
                return Event(groupedWatch ? "Ability watch complete" : result);
            // A three-field receipt belongs only to the current formation.
            // Retain the old two-field contract for earlier signed owners.
            case "hero" when request != null && !watching && reinforcement > 0 &&
                (armyFirst ? ((tracking | reported) & 16) == 0 : (reported & 16) != 0) &&
                (reported & 4) == 0 && keyByRole[2] == 0 &&
                (Args(4, 2, 90) || armyFirst && Args(4, 0, 0, 32) && v[3] > 0) &&
                v[0] == HeroOrder[reinforcement] &&
                (v[1] == 0 ? v[2] == 0 : armyFirst && v[2] == 0 || SupportedKey(v[2]) && !keyByRole.Contains(v[2])):
                if (v.Length == 4)
                {
                    reinforcement = reinforcement < 3 ? reinforcement + 1 : 0;
                    string check = v[3] <= 16 ? "Before selection" : "Selection not confirmed";
                    string why = ((v[3] - 1) % 16 + 1) switch
                    {
                        2 or 10 or 14 => "Possible active card",
                        7 => "Card moved",
                        8 or 15 => "Outline unclear",
                        9 => "Time limit",
                        11 when v[0] == 4 && v[3] == 11 => "Mode shortcut unclear",
                        12 or 16 => "Neighbor changed",
                        13 => "Portrait changed",
                        _ => "Readiness unclear"
                    };
                    return Event($"Hero {v[0]} skipped · {check} · {why}");
                }
                if (v[1] == 1)
                {
                    eligiblePowers |= 1 << v[0];
                    if (armyFirst) abilityLane = lastArmyEntry;
                }
                keyByRole[5 + reinforcement] = v[2];
                bool advance = v[1] == 1 || armyFirst && v[1] == 2;
                reinforcement = advance && reinforcement < 3 ? reinforcement + 1 : 0;
                if (v[1] == 2) finishMode = 7;
                return Event(v[1] == 0 ? $"Hero {v[0]} · No clear follow-up, hold" :
                    $"Hero {v[0]} · " + (v[2] == 0 ? "Card" : $"Key {KeyName(v[2])}") + " · " +
                    (v[1] == 1 ? "Health appeared" : "No confirmed health bar · No retry"));
            case "hero" when request != null && !watching && nextHero > 0 &&
                (reported & 16) != 0 && (reported & 4) == 0 &&
                Args(4, 2) && v[0] == HeroOrder[nextHero - 1]:
                nextHero = v[1] == 1 && nextHero < HeroOrder.Length ? nextHero + 1 : 0;
                return Event($"Hero {v[0]} · " + (v[1] switch
                {
                    1 => "Health bar appeared",
                    2 => "Order sent, no clear health bar. No retry.",
                    _ => "Card or selection unclear. Group held."
                }));
            // Live cleanup context is bound to the health and motion outcome.
            // Legacy RV1 only records the number of confirmed card decreases.
            case "aid" when request != null && ready && !watching && assessed && spent == stock &&
                changes == 0 && (air & 4) != 0 && (reported & 4) == 0 &&
                (air & 16) == (reported & 16) && Args(2, 2, groups, groups, 7, 7) && v[0] == 2 &&
                v[4] == finishMode && (v[2] > 0) == (v[1] >= 1) && (v[3] > 0) == (v[1] == 2) &&
                (finishMode == 7 ? v[5] == 7 : v[5] != 7) &&
                (finishMode < 4 || v[2] != finishMode - 3 && v[3] != finishMode - 3) &&
                (v[5] == 0 ? v[1] > 0 : v[1] == 0 || v[1] == 1 && v[5] is 4 or 5 or 6):
                reported |= 4;
                string entry = v[1] switch
                {
                    2 when v[2] != v[3] => $"Entries {v[2]} → {v[3]}",
                    > 0 => $"Entry {v[2]}",
                    _ => "No confirmed drop"
                };
                string outcome = v[5] switch
                {
                    1 => "Input budget reached",
                    2 => "No clear approach",
                    3 or 4 => "Card or selection unclear",
                    5 => "Approach changed",
                    6 => "Count unclear · No retry",
                    7 => "Prior order unconfirmed · Hold",
                    _ when finishMode > 3 => $"Avoid retreat at {finishMode - 3}",
                    _ when finishMode > 0 && v[2] == finishMode => "Follow the advance",
                    _ => "Stronger motion inside a quiet edge"
                };
                return Event($"Archers · {entry} · {outcome}");
            // The first decrease is in RV1. A distinct second charge is
            // live-only, like the individual heroes and their health.
            case "relief" when request != null && ready && airLine && !watching && !secondHeal &&
                assessed && spent == stock && changes == 0 && firstHeal != null && (reported & 4) == 0 &&
                (Args(4, 0, 6) && v[0] == 4 && v[2] is 4 or 5 or 6 ||
                 Args(4, 1, 752, 405, 130, 11999, 12) && v[0] == 4 && v[1] == 1 && v[2] >= 208 &&
                 v[3] >= 70 && v[4] == firstHeal.Radius && v[6] == 12 && firstHeal.Separate(v[2], v[3])):
                secondHeal = true;
                if (v[1] == 0) return Event(v[2] switch
                {
                    4 => "Second Heal held · Selection changed",
                    5 => "Second Heal held · No separate group",
                    _ => "Second Heal sent · Count unclear, no retry"
                });
                var relief = Event("Second Heal confirmed · Separate group");
                relief.Zone = new Area(v);
                return relief;
            case "aid" when ready && !watching && air != 0 &&
                (Args(4, 2) || (airLine || request == null) && air is 7 or 15 && stock == 8 && spent == stock &&
                    reserve == 0 && Args(1, 6) && v[0] == 1 ||
                    request != null && Args(4, 0, 6) && v[0] >= 3 && v[2] > 0 ||
                    Args(4, 1, 752, 405, 130, 17999, 18) && v[0] >= 3 && v[1] == 1 &&
                    v[2] >= 208 && v[3] >= 70 && (v[4] == 0 || v[4] >= 35) &&
                    v[6] == (v[0] == 3 ? 18 : 12) && v[5] < 1000 * v[6]) && v[0] >= 1 &&
                (air & (1 << v[0])) != 0 && (reported & (1 << v[0])) == 0 &&
                (v[1] == 0 || spent > 0 && changes == 0) && (v[0] <= 2 || v[1] <= 1):
                reported |= 1 << v[0];
                var role = v[0] switch { 1 => "Balloons", 2 => "Archers", 3 => "Rage", _ => "Heal" };
                if (v.Length == 3)
                {
                    string detail = v[2] switch
                    {
                        1 => "Held for the lead stack or input limit",
                        2 => "No active group in range",
                        3 => "Card or charge count unclear",
                        4 => "Selection could not be confirmed",
                        5 => "Lost the moving group before casting",
                        _ => "Order sent, charge change unclear. No retry."
                    };
                    return Event($"{role} · {detail}");
                }
                var aid = Event(v[1] == 0 ? $"{role} · No confirmed use" : $"{role} · {v[1]} confirmed");
                if (v.Length == 7)
                {
                    aid.Zone = new Area(v);
                    if (airLine && v[0] == 4) firstHeal = aid.Zone;
                    aid.Numbers = new[] { v[0], v[1] };
                }
                return aid;
            case "label" when ready && !watching && Args() && changes < 3 && spent + changes + 1 < stock:
                changes++;
                return Event($"Counter changed  ·  Rechecking digits  ·  Last confirmed {stock - spent} of {stock}");
            case "deployed" when ready && !watching && Args(stock, stock) && v[0] > spent + changes && v[0] + v[1] == stock:
                changes = 0;
                spent = v[0];
                return Event($"Stack decreased by {spent} of {stock}  ·  {v[1]} remaining");
            case "response" when !airLine && spent > 0 && changes == 0 && !watching && !revised && Args(3, stock, 101) &&
                v[0] > 0 && v[0] <= groups && v[1] == stock - spent && v[1] > 0:
                revised = true;
                lastArmyEntry = v[0];
                return Event($"Reserve  ·  {v[1]} toward entry {v[0]}  ·  " +
                    (v[2] == 101 ? "No damage reading" : $"Observed damage {v[2]}%"));
            case "reinforced" when air == 0 && spent > 0 && !watching && Args(24) && v[0] > support:
                support = v[0];
                return Event($"Support cards changed  ·  {support}");
            case "monitor" when request != null && ready && !watching && airLine && armyFirst &&
                    LineSupport && damage >= 0 && Args(32, 4) && v[0] == 32 && v[1] > 0:
                watching = true;
                string cause = v[1] switch
                {
                    1 => "Capture gap",
                    2 => "Stale hero frame",
                    4 => "Field changed",
                    _ => "Hero readback stopped"
                };
                return Event($"{cause} · Input off · Watching for the result");
            case "monitor" when request != null && ready && !watching && revised && spent == stock &&
                    !assessed && changes == 0 && damage >= 0 && (air & 7) == 7 &&
                    Args(34) && v[0] == 34:
                watching = true;
                return Event("GX-34 · Field changed after the reserve. Input off · Watching for the result");
            case "monitor" when Assault != 0 && issued > 0 && !watching && Args():
                watching = true;
                return Event($"{issued} sent · {confirmed} immediate changes · Watching for the result");
            case "monitor" when spent > 0 && !watching && Args():
                watching = true;
                return Event("Control released  ·  Watching for the result");
            // A live check can confirm the last observation or report a gap.
            // It has no authority to advance damage or produce a score.
            case "pulse" when watching && request != null && Args(56, 1) &&
                v[0] == pulses + 1 && (v[1] == 0 || damage >= 0):
                pulses++;
                return Event(v[1] == 1 ? $"Watching  ·  Confirmed {damage}% again" :
                    "Watching  ·  Waiting for a stable damage reading");
            case "meter" when ready && Args(100) && v[0] > damage:
                damage = v[0];
                return Event($"Observed in battle  ·  {damage}% damage");
            case "villageScore" when watching && Args(3, 100) && v[1] >= damage && ValidScore(v[0], v[1]):
                final = true;
                return Event($"Final screen  ·  {v[1]}%  ·  {v[0]}/3 stars");
            case "done" when watching && Args():
                if (final) return Event("Private battle ended. Final screen confirmed.", VillageOutcome.FinalConfirmed);
                if (panel != null) return Event($"{panel}. Live meter read {damage}%. Excluded from learning.", VillageOutcome.FinalUnavailable);
                return Event(Assault != 0 ? "Attack ended. Final score unavailable." :
                    "Private deployment observed. No final score confirmed.", VillageOutcome.FinalUnavailable);
            default: throw new InvalidDataException();
        }
    }
}
