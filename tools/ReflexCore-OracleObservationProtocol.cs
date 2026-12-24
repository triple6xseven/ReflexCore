using System;
using System.Globalization;
using System.Text;

namespace ReflexCore.Bridge
{
    // Shared, pure OW1 codec. Not a listener, MCP registration, grant or
    // authentication mechanism. The existing verified local Studio transport
    // must supply the actual connection identity and monotonic round-trip.
    // Request/response strings are exact ASCII framing, excluding the request LF.
    internal static class OracleObservationProtocol
    {
        internal const string Version = "OW1";
        internal const string PipePrefix = "ReflexCore.Studio.OracleMetadata.";
        internal const string Schema = "reflexcore.oracle.observation.v1";
        internal const int RequestChars = 74;
        internal const int RequestFrameBytes = RequestChars + 1; // exactly one LF
        internal const int MaxReplyChars = 192; // ASCII, no LF
        internal const int FreshnessLimitMs = 650;
        internal const int MaxWidth = 960, MaxHeight = 2160;
        internal const long MaxJsonInteger = 9007199254740991L;
        internal const string UnavailablePayload = "unavailable";

        internal struct Request
        {
            internal readonly Guid Connection, Ticket;
            internal Request(Guid connection, Guid ticket) { Connection = connection; Ticket = ticket; }
        }

        // The producer maps the independently granted, verified structural
        // snapshot into these primitive fields. No general serializer or strings
        // from the target window, OCR, pixels, model or private identifiers.
        internal struct Observation
        {
            internal readonly Guid Id;
            internal readonly long Generation, Sequence;
            internal readonly int Width, Height, AgeMs;
            internal Observation(Guid id, long generation, long sequence, int width, int height, int ageMs)
            {
                Id = id; Generation = generation; Sequence = sequence;
                Width = width; Height = height; AgeMs = ageMs;
            }
        }

        private static bool Valid(Request request)
        {
            return request.Connection != Guid.Empty && request.Ticket != Guid.Empty && request.Connection != request.Ticket;
        }

        private static bool Valid(Request request, Observation value)
        {
            return Valid(request) && value.Id != Guid.Empty && value.Id != request.Connection && value.Id != request.Ticket &&
                value.Generation > 0 && value.Generation <= MaxJsonInteger && value.Sequence > 0 && value.Sequence <= MaxJsonInteger &&
                value.Width > 0 && value.Width <= MaxWidth && value.Height > 0 && value.Height <= MaxHeight &&
                value.AgeMs >= 0 && value.AgeMs <= FreshnessLimitMs;
        }

        private static bool CanonicalId(string text, out Guid value)
        {
            value = Guid.Empty;
            return text != null && text.Length == 32 && Guid.TryParseExact(text, "N", out value) &&
                value != Guid.Empty && String.Equals(text, value.ToString("N"), StringComparison.Ordinal);
        }

        private static bool Number(string text, long minimum, long maximum, out long value)
        {
            value = 0;
            // Fixed grammar; no whitespace, sign, leading zero, Unicode numeral,
            // exponent, decimal, culture-specific grouping or overflow.
            if (String.IsNullOrEmpty(text) || text.Length > 16 ||
                !Int64.TryParse(text, NumberStyles.None, CultureInfo.InvariantCulture, out value) ||
                value < minimum || value > maximum) return false;
            return String.Equals(text, value.ToString(CultureInfo.InvariantCulture), StringComparison.Ordinal);
        }

        internal static bool TryFormatRequest(Request request, out string line)
        {
            line = null;
            if (!Valid(request)) return false;
            line = Version + " " + request.Connection.ToString("N") + " read " + request.Ticket.ToString("N");
            return true;
        }

        private static bool Printable(byte[] bytes, int count)
        {
            if (bytes == null || count <= 0 || count > bytes.Length) return false;
            for (int i = 0; i < count; ++i)
                if (bytes[i] < 0x20 || bytes[i] > 0x7e) return false;
            return true;
        }

        // For a complete frame read by the bounded listener. Reject
        // non-ASCII and extra bytes before allocating the small string.
        internal static bool TryParseRequestFrame(byte[] bytes, int count, out Request request)
        {
            request = default(Request);
            if (count != RequestFrameBytes || bytes == null || count > bytes.Length ||
                bytes[count - 1] != (byte)'\n' || !Printable(bytes, count - 1)) return false;
            return TryParseRequest(Encoding.ASCII.GetString(bytes, 0, count - 1), out request);
        }

        internal static bool TryParseRequest(string line, out Request request)
        {
            request = default(Request);
            if (line == null || line.Length != RequestChars) return false;
            var p = line.Split(' ');
            Guid connection, ticket;
            if (p.Length != 4 || p[0] != Version || p[2] != "read" ||
                !CanonicalId(p[1], out connection) || !CanonicalId(p[3], out ticket)) return false;
            var candidate = new Request(connection, ticket);
            if (!Valid(candidate)) return false;
            request = candidate;
            return true;
        }

        // The Studio listener prepends "OW1 ". A
        // generic unavailable response contains no data, IDs or error text.
        internal static bool TryFormatReplyPayload(Request request, Observation value, out string payload)
        {
            payload = null;
            if (!Valid(request, value)) return false;
            payload = String.Join(" ", new[] { "fresh_displayed", request.Connection.ToString("N"),
                request.Ticket.ToString("N"), value.Id.ToString("N"),
                value.Generation.ToString(CultureInfo.InvariantCulture), value.Sequence.ToString(CultureInfo.InvariantCulture),
                value.Width.ToString(CultureInfo.InvariantCulture), value.Height.ToString(CultureInfo.InvariantCulture),
                value.AgeMs.ToString(CultureInfo.InvariantCulture), "end" });
            return true;
        }

        // Age at the complete local response read is bounded above by the
        // producer's rounded-up age + the entire elapsed local exchange. Using
        // decimal avoids integer overflow and rounding *down* near boundaries
        // for even extreme positive Stopwatch frequency/tick values.
        private static bool TryUpperAge(int reportedAgeMs, long startedTicks, long completedTicks,
            long frequency, out int upperAgeMs)
        {
            upperAgeMs = 0;
            if (reportedAgeMs < 0 || reportedAgeMs > FreshnessLimitMs || frequency <= 0 ||
                startedTicks < 0 || completedTicks < startedTicks) return false;
            long elapsed = completedTicks - startedTicks;
            decimal milliseconds = (decimal)elapsed * 1000m / frequency;
            if (milliseconds > FreshnessLimitMs - reportedAgeMs) return false;
            upperAgeMs = reportedAgeMs + (int)Decimal.Ceiling(milliseconds);
            return upperAgeMs <= FreshnessLimitMs;
        }

        // expected derives from the one outstanding local request; the times
        // are trusted Stopwatch samples before writing and after complete read
        // and identity checks, not user/tool fields. The transport must reject
        // unverified pipe identities/revoked grants, and never retry a consumed
        // ticket after loss. This codec cannot by itself attest either fact.
        internal static bool TryDecodeReply(string line, Request expected, long startedTicks, long completedTicks,
            long frequency, out object packet)
        {
            packet = null;
            if (!Valid(expected) || line == null || line.Length > MaxReplyChars || line.Length == 0) return false;
            var p = line.Split(' ');
            Guid connection, ticket, observation;
            long generation, sequence, width, height, age;
            // The final fixed literal prevents an early EOF from turning a
            // partially read variable-width age (e.g. 650 -> 65) into a valid frame.
            if (p.Length != 11 || p[0] != Version || p[1] != "fresh_displayed" || p[10] != "end" ||
                !CanonicalId(p[2], out connection) || connection != expected.Connection ||
                !CanonicalId(p[3], out ticket) || ticket != expected.Ticket || !CanonicalId(p[4], out observation) ||
                !Number(p[5], 1, MaxJsonInteger, out generation) || !Number(p[6], 1, MaxJsonInteger, out sequence) ||
                !Number(p[7], 1, MaxWidth, out width) || !Number(p[8], 1, MaxHeight, out height) ||
                !Number(p[9], 0, FreshnessLimitMs, out age)) return false;
            var value = new Observation(observation, generation, sequence, (int)width, (int)height, (int)age);
            int upperAge;
            if (!Valid(expected, value) || !TryUpperAge(value.AgeMs, startedTicks, completedTicks, frequency, out upperAge))
                return false;
            // Wire correlation stays private. The public allowlist is fixed,
            // and the conservative age is not a guarantee of later delivery freshness.
            packet = new
            {
                schema = Schema, status = "fresh_displayed", observation_id = value.Id.ToString("N"),
                generation = value.Generation, sequence = value.Sequence, width = value.Width, height = value.Height,
                age_ms = upperAge, freshness_limit_ms = FreshnessLimitMs, execution_authority = false
            };
            return true;
        }

        // For a complete EOF-terminated response read into a bounded buffer.
        // count is the actual number of received bytes, not buffer capacity.
        internal static bool TryDecodeReplyFrame(byte[] bytes, int count, Request expected, long startedTicks,
            long completedTicks, long frequency, out object packet)
        {
            packet = null;
            if (count <= 0 || count > MaxReplyChars || !Printable(bytes, count)) return false;
            return TryDecodeReply(Encoding.ASCII.GetString(bytes, 0, count), expected, startedTicks,
                completedTicks, frequency, out packet);
        }

        internal static object UnavailablePacket()
        {
            return new { schema = Schema, status = "unavailable", execution_authority = false };
        }
    }
}
