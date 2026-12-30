using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;

namespace ReflexCore.Studio;

// A cooperating app advertises its own current document on its own window.
// The reader derives the same opaque name from the selected, reopened file.
// No paths, report values or acceptance decisions cross this boundary.
internal static class ReplayPublication
{
    internal static string Key(OrdinaryFile.HandleInfo file, byte[] digest)
    {
        if (digest?.Length != 32) throw new InvalidDataException();
        using var buffer = new MemoryStream(68);
        using var writer = new BinaryWriter(buffer, Encoding.UTF8, true);
        writer.Write(file.Volume);
        writer.Write(file.IndexLow); writer.Write(file.IndexHigh);
        writer.Write(file.CreatedLow); writer.Write(file.CreatedHigh);
        writer.Write(file.WrittenLow); writer.Write(file.WrittenHigh);
        writer.Write(file.SizeLow); writer.Write(file.SizeHigh);
        writer.Write(digest);
        writer.Flush();
        using var sha = SHA256.Create();
        return "ReflexCore.Export.1." + BitConverter.ToString(sha.ComputeHash(buffer.ToArray())).Replace("-", "");
    }
}
