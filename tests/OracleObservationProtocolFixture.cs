using System;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading;
using ReflexCore.Bridge;
using Wire = ReflexCore.Bridge.OracleObservationProtocol;

// Exact production codec + inert synthetic values. No named pipe, source
// observation, local grant, capture, target input or actual Codex session.
static class OracleObservationProtocolFixture
{
    static readonly Guid Client = Guid.Parse("aabbccdd-1111-2222-3333-444444444444");
    static readonly Guid Ticket = Guid.Parse("aabbccdd-5555-6666-7777-888888888888");
    static readonly Guid Id = Guid.Parse("aabbccdd-9999-aaaa-bbbb-cccccccccccc");
    static readonly Guid Stranger = Guid.Parse("aabbccdd-dddd-eeee-ffff-111111111111");
    static readonly Wire.Request Request = new Wire.Request(Client, Ticket);
    const long Hz = 10000000;
    static int checks;

    static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
        ++checks;
    }

    static Wire.Observation Value(int age = 0, long generation = 2, long sequence = 10,
        int width = 960, int height = 540)
    { return new Wire.Observation(Id, generation, sequence, width, height, age); }

    static string Reply(Wire.Observation value)
    {
        string payload;
        Check(Wire.TryFormatReplyPayload(Request, value, out payload), "encode verified structural fixture");
        Check(payload != null && !payload.StartsWith("OW1 ", StringComparison.Ordinal), "listener owns prefix");
        return Wire.Version + " " + payload;
    }

    static JsonElement Decode(string line, long start, long end, long frequency)
    {
        object packet;
        Check(Wire.TryDecodeReply(line, Request, start, end, frequency, out packet) && packet != null, "decode bound reply");
        return JsonSerializer.SerializeToElement(packet);
    }

    static void Deny(string line, long start = 10, long end = 10, long frequency = Hz)
    {
        object packet;
        Check(!Wire.TryDecodeReply(line, Request, start, end, frequency, out packet) && packet == null, "refusal has no packet");
    }

    static string Change(string line, int index, string part)
    {
        string[] fields = line.Split(' ');
        fields[index] = part;
        return String.Join(" ", fields);
    }

    static void RequestGrammar()
    {
        string line;
        Check(Wire.TryFormatRequest(Request, out line) && line == "OW1 " + Client.ToString("N") + " read " + Ticket.ToString("N"), "canonical request");
        Check(line.Length == Wire.RequestChars && Encoding.ASCII.GetByteCount(line) == 74, "bounded request without LF");
        Wire.Request parsed;
        Check(Wire.TryParseRequest(line, out parsed) && parsed.Connection == Client && parsed.Ticket == Ticket, "exact request roundtrip");
        string[] malformed = { null, "", line + "\n", line + "\r", " " + line, line + " ", line.Replace(" read ", "  read "),
            line.Replace(" read ", " press "), line.Replace(" read ", " stop "), line.Replace(" read ", " READ "),
            line.Replace("OW1", "SW1"), line.Replace("OW1", "ow1"), line + " extra", line.Substring(0, line.Length - 1),
            Change(line, 1, Client.ToString("N").ToUpperInvariant()), Change(line, 1, Guid.Empty.ToString("N")),
            Change(line, 3, Guid.Empty.ToString("N")), Change(line, 3, Client.ToString("N")),
            Change(line, 3, Ticket.ToString("D")), Change(line, 3, "-"), new string('a', 1000), line + "\n" + line };
        foreach (string bad in malformed)
            Check(!Wire.TryParseRequest(bad, out parsed) && parsed.Connection == Guid.Empty && parsed.Ticket == Guid.Empty, "bad request no identity");
        foreach (char ch in new[] {'\0', '\t', '\r', '\n', '\u00a0', '\uff10', '?'})
            for (int i = 0; i < line.Length; ++i)
            {
                string bad = line.Substring(0, i) + ch + line.Substring(i+1);
                Check(!Wire.TryParseRequest(bad, out parsed) && parsed.Connection == Guid.Empty && parsed.Ticket == Guid.Empty, "reject invalid character at every request position");
            }
        foreach (Wire.Request invalid in new[] {default(Wire.Request), new Wire.Request(Guid.Empty, Ticket),
            new Wire.Request(Client, Guid.Empty), new Wire.Request(Client, Client)})
            Check(!Wire.TryFormatRequest(invalid, out line) && line == null, "invalid encoder request no line");
    }

    static void ByteFraming()
    {
        string line;
        Wire.TryFormatRequest(Request, out line);
        byte[] frame = Encoding.ASCII.GetBytes(line + "\n");
        Wire.Request parsed;
        Check(frame.Length == Wire.RequestFrameBytes && Wire.TryParseRequestFrame(frame, frame.Length, out parsed) &&
            parsed.Connection == Client && parsed.Ticket == Ticket, "exact raw LF request frame");
        byte[] capacity = new byte[128]; Array.Copy(frame, capacity, frame.Length);
        Check(Wire.TryParseRequestFrame(capacity, frame.Length, out parsed), "ignore unread buffer capacity only");
        foreach (int count in new[] {-1, 0, frame.Length - 1, frame.Length + 1, Int32.MaxValue})
            Check(!Wire.TryParseRequestFrame(frame, count, out parsed) && parsed.Connection == Guid.Empty && parsed.Ticket == Guid.Empty, "bad request byte count");
        Check(!Wire.TryParseRequestFrame(null, Wire.RequestFrameBytes, out parsed), "null frame");
        foreach (byte value in new byte[] {0, 0x0d, 0x0a, 0x7f, 0x80, 0xff})
            for (int i = 0; i < frame.Length - 1; ++i)
            {
                byte[] bad = (byte[])frame.Clone(); bad[i] = value;
                Check(!Wire.TryParseRequestFrame(bad, bad.Length, out parsed) && parsed.Connection == Guid.Empty && parsed.Ticket == Guid.Empty,
                    "raw nonprintable/nonASCII request rejected before conversion");
            }
        var malformed = Encoding.ASCII.GetBytes(line + "\r\n");
        Check(!Wire.TryParseRequestFrame(malformed, malformed.Length, out parsed), "CRLF rejected");
        string response = Reply(Value()); frame = Encoding.ASCII.GetBytes(response); object packet;
        Check(Wire.TryDecodeReplyFrame(frame, frame.Length, Request, 1, 1, Hz, out packet) && packet != null, "raw EOF reply");
        capacity = new byte[Wire.MaxReplyChars + 1]; Array.Copy(frame, capacity, frame.Length);
        Check(Wire.TryDecodeReplyFrame(capacity, frame.Length, Request, 1, 1, Hz, out packet) && packet != null, "reply uses actual count");
        foreach (int count in new[] {-1, 0, frame.Length - 1, frame.Length + 1, Int32.MaxValue})
            Check(!Wire.TryDecodeReplyFrame(frame, count, Request, 1, 1, Hz, out packet) && packet == null, "bad reply byte count");
        Check(!Wire.TryDecodeReplyFrame(null, 1, Request, 1, 1, Hz, out packet) && packet == null, "null reply frame");
        Check(!Wire.TryDecodeReplyFrame(capacity, capacity.Length, Request, 1, 1, Hz, out packet) && packet == null, "oversize sentinel");
        foreach (byte value in new byte[] {0, 0x0d, 0x0a, 0x7f, 0x80, 0xff})
            for (int i = 0; i < frame.Length; ++i)
            {
                byte[] bad = (byte[])frame.Clone(); bad[i] = value;
                Check(!Wire.TryDecodeReplyFrame(bad, bad.Length, Request, 1, 1, Hz, out packet) && packet == null,
                    "raw nonprintable/nonASCII reply rejected before conversion");
            }
        malformed = Encoding.ASCII.GetBytes(response + "\n");
        Check(!Wire.TryDecodeReplyFrame(malformed, malformed.Length, Request, 1, 1, Hz, out packet) && packet == null, "trailing LF reply rejected");
        // Every proper EOF prefix must fail, including a cut in the final
        // multi-digit age (650 -> 65 or 6). No valid shorter numeric suffix.
        foreach (int age in new[] {0, 17, 100, 649, 650})
        {
            response = Reply(Value(age)); frame = Encoding.ASCII.GetBytes(response);
            for (int count = 0; count < frame.Length; ++count)
            {
                Check(!Wire.TryDecodeReplyFrame(frame, count, Request, 1, 1, Hz, out packet) && packet == null,
                    "premature EOF rejects every proper prefix");
                Deny(response.Substring(0, count));
            }
        }
        Deny(Change(Reply(Value(650)), 10, "en")); Deny(Change(Reply(Value(650)), 10, "END"));
    }

    static void ProjectionAndCulture()
    {
        CultureInfo old = Thread.CurrentThread.CurrentCulture;
        try
        {
            Thread.CurrentThread.CurrentCulture = CultureInfo.GetCultureInfo("ar-SA");
            string line = Reply(Value(17));
            Check(line == "OW1 fresh_displayed " + Client.ToString("N") + " " + Ticket.ToString("N") + " " +
                Id.ToString("N") + " 2 10 960 540 17 end", "canonical culture-invariant wire");
            JsonElement json = Decode(line, 100, 101, Hz);
            string[] keys = json.EnumerateObject().Select(p => p.Name).OrderBy(n => n).ToArray();
            string[] expected = new[] {"schema", "status", "observation_id", "generation", "sequence", "width", "height",
                "age_ms", "freshness_limit_ms", "execution_authority"}.OrderBy(n => n).ToArray();
            Check(keys.SequenceEqual(expected), "fixed public fields only");
            Check(json.GetProperty("schema").GetString() == Wire.Schema && json.GetProperty("status").GetString() == "fresh_displayed", "fixed status/schema");
            Check(json.GetProperty("observation_id").GetString() == Id.ToString("N") &&
                json.GetProperty("generation").GetInt64() == 2 && json.GetProperty("sequence").GetInt64() == 10 &&
                json.GetProperty("width").GetInt32() == 960 && json.GetProperty("height").GetInt32() == 540, "numbers preserved");
            Check(json.GetProperty("age_ms").GetInt32() == 18 && json.GetProperty("freshness_limit_ms").GetInt32() == 650 &&
                !json.GetProperty("execution_authority").GetBoolean(), "age upper bound and never action authority");
            string text = json.GetRawText();
            Check(!text.Contains(Client.ToString("N")) && !text.Contains(Ticket.ToString("N")) && Encoding.UTF8.GetByteCount(text) <= 512,
                "bounded JSON hides internal owner/ticket");
            JsonElement unavailable = JsonSerializer.SerializeToElement(Wire.UnavailablePacket());
            Check(unavailable.EnumerateObject().Select(p => p.Name).OrderBy(n => n)
                .SequenceEqual(new[]{"execution_authority","schema","status"}), "generic unavailable whitelist");
            Check(unavailable.GetProperty("status").GetString() == "unavailable" && !unavailable.GetProperty("execution_authority").GetBoolean(), "unavailable no authority");
            Deny("OW1 " + Wire.UnavailablePayload);
        }
        finally { Thread.CurrentThread.CurrentCulture = old; }
    }

    static void MalformedReplies()
    {
        string line = Reply(Value());
        foreach (string bad in new[] {null, "", "OW1 unavailable", "OW1 unknown", line + "\n", line + "\r", line + " ", " " + line,
            line.Replace("OW1", "SC1"), Change(line, 1, "ready"), Change(line, 1, "invoked"), line + " arbitrary_private_canary",
            line + "\n" + line, new string('x', Wire.MaxReplyChars + 1), line.Substring(0, line.Length - 2),
            Change(line, 2, Stranger.ToString("N")), Change(line, 3, Stranger.ToString("N")),
            Change(line, 2, Client.ToString("N").ToUpperInvariant()), Change(line, 3, Guid.Empty.ToString("N")),
            Change(line, 4, Id.ToString("N").ToUpperInvariant()), Change(line, 4, Guid.Empty.ToString("N")),
            Change(line, 4, Client.ToString("N")), Change(line, 4, Ticket.ToString("N")), Change(line, 4, Id.ToString("D"))}) Deny(bad);
        foreach (char ch in new[] {'\0', '\t', '\r', '\n', '\u00a0', '\uff10', '?'})
            for (int i = 0; i < line.Length; ++i)
                Deny(line.Substring(0, i) + ch + line.Substring(i+1));
        for (int i = 5; i <= 9; ++i)
            foreach (string number in new[] {"", "00", "01", "+1", "-1", "1.0", "1e0", "0x1", "1,000", "١", "１", "9223372036854775808", "9007199254740992"})
                Deny(Change(line, i, number));
        Deny(Change(line, 5, "0")); Deny(Change(line, 6, "0"));
        Deny(Change(line, 7, "0")); Deny(Change(line, 7, "961"));
        Deny(Change(line, 8, "0")); Deny(Change(line, 8, "2161")); Deny(Change(line, 9, "651"));
        object packet;
        Check(!Wire.TryDecodeReply(line, default(Wire.Request), 1, 1, Hz, out packet) && packet == null, "no outstanding request");
        Check(!Wire.TryDecodeReply(line, new Wire.Request(Client, Stranger), 1, 1, Hz, out packet) && packet == null, "stale outstanding ticket");
        Check(!Wire.TryDecodeReply(line, new Wire.Request(Stranger, Ticket), 1, 1, Hz, out packet) && packet == null, "different outstanding connection");
        Check(!Wire.TryDecodeReply(line, new Wire.Request(Client, Client), 1, 1, Hz, out packet) && packet == null, "invalid correlation context");
    }

    static void EncodeAndFreshnessBoundaries()
    {
        foreach (Wire.Observation invalid in new[] {default(Wire.Observation), new Wire.Observation(Client, 1, 1, 1, 1, 0),
            new Wire.Observation(Ticket, 1, 1, 1, 1, 0), Value(-1), Value(651), Value(0, 0), Value(0, 1, 0),
            Value(0, Wire.MaxJsonInteger + 1), Value(0, 1, Wire.MaxJsonInteger + 1), Value(0, 1, 1, 0),
            Value(0, 1, 1, 961), Value(0, 1, 1, 1, 0), Value(0, 1, 1, 1, 2161)})
        {
            string payload;
            Check(!Wire.TryFormatReplyPayload(Request, invalid, out payload) && payload == null, "malformed producer no payload");
        }
        string absent;
        Check(!Wire.TryFormatReplyPayload(default(Wire.Request), Value(), out absent) && absent == null, "bad producer correlation");
        var maximum = Reply(Value(650, Wire.MaxJsonInteger, Wire.MaxJsonInteger, 960, 2160));
        Check(maximum.Length <= Wire.MaxReplyChars, "maximal canonical bounded message");
        var maxPacket = Decode(maximum, 5, 5, Hz);
        Check(maxPacket.GetProperty("generation").GetInt64() == Wire.MaxJsonInteger && maxPacket.GetProperty("sequence").GetInt64() == Wire.MaxJsonInteger &&
            maxPacket.GetProperty("age_ms").GetInt32() == 650, "max exact integer and freshness boundaries");
        Deny(maximum, 5, 6, Hz);
        string line = Reply(Value(649));
        Check(Decode(line, 7, 10007, Hz).GetProperty("age_ms").GetInt32() == 650, "650ms exact after RTT");
        Deny(line, 7, 10008, Hz);
        // Difference from 1ms is ~1/long.MaxValue, below double precision.
        Check(Decode(line, 0, 9223372036854775L, 9223372036854775001L).GetProperty("age_ms").GetInt32() == 650,
            "just below integer-ms at extreme frequency");
        Deny(line, 0, 9223372036854775L, 9223372036854774999L);
        line = Reply(Value(0, 1, 1, 1, 1));
        Check(Decode(line, 0, 6500000, Hz).GetProperty("age_ms").GetInt32() == 650, "zero age plus exact full roundtrip");
        Deny(line, 0, 6500001, Hz); Deny(line, 3, 2, Hz); Deny(line, -1, 1, Hz); Deny(line, 0, 1, 0);
        Deny(line, 0, 1, -Hz); Deny(line, 0, long.MaxValue, 1);
        Deny(line, long.MinValue, long.MaxValue, Hz);
        Check(Decode(line, long.MaxValue-1, long.MaxValue, long.MaxValue).GetProperty("age_ms").GetInt32() == 1,
            "tiny positive extreme RTT rounds up without overflow");
        Deny(maximum, long.MaxValue-1, long.MaxValue, long.MaxValue);
        Deny(line, 0, long.MaxValue, long.MaxValue); // 1000ms
        Check(Decode(line, 0, 1, 3).GetProperty("age_ms").GetInt32() == 334, "non-integral frequency conservative ceiling");
    }

    static int Main()
    {
        RequestGrammar(); ByteFraming(); ProjectionAndCulture(); MalformedReplies(); EncodeAndFreshnessBoundaries();
        Console.WriteLine("PASS Oracle observation protocol: " + checks + " checks; synthetic metadata only");
        return 0;
    }
}
