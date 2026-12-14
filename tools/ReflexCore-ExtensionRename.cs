using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using Microsoft.Win32.SafeHandles;

namespace ReflexCore.Control
{
    public sealed class ExtensionRename
    {
        const int EntryLimit = 4096;
        const uint ReadAttributes = 0x80, DeleteAccess = 0x10000;
        const uint ShareRead = 1, ShareDelete = 4;
        const uint OpenExisting = 3, OpenReparsePoint = 0x00200000, BackupSemantics = 0x02000000;
        const int FileRenameInfo = 3, FileIdInfo = 18, ErrorFileNotFound = 2;
        const string JournalSchema = "reflexcore.rename.journal.v2";
        const string Extension = @"\.?[a-z0-9][a-z0-9_-]{0,31}";
        const RegexOptions MatchOptions = RegexOptions.IgnoreCase | RegexOptions.CultureInvariant;
        static readonly Regex Request = new Regex(
            @"\A(?:(?:change|rename)(?: the)? extensions?(?: of all files)?|(?:измени|поменяй|переименуй) расширени[ея](?: (?:всех файлов|у всех файлов))?)" +
            @"\s+(?:(?:from|с)\s+(?<from>" + Extension + @")\s+)?(?:to|на)\s+(?<to>" + Extension + @")[.!]?\z", MatchOptions);
        static readonly Regex ValidExtension = new Regex(@"\A" + Extension + @"\z", MatchOptions);

        [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
        static extern SafeFileHandle CreateFile(string path, uint access, uint share, IntPtr security,
            uint disposition, uint flags, IntPtr template);

        [DllImport("kernel32.dll", SetLastError=true)]
        static extern bool GetFileInformationByHandle(SafeFileHandle file, out HandleInformation information);

        [DllImport("kernel32.dll", SetLastError=true)]
        static extern bool GetFileInformationByHandleEx(SafeFileHandle file, int informationClass, out FileIdentity identity, int size);

        [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
        static extern bool GetVolumeInformationByHandleW(SafeFileHandle file, IntPtr volumeName, uint volumeNameLength,
            out uint serial, out uint maxComponentLength, out uint flags, StringBuilder fileSystem, uint fileSystemLength);

        [DllImport("kernel32.dll", SetLastError=true)]
        static extern bool SetFileInformationByHandle(SafeFileHandle file, int informationClass, IntPtr information, int size);

        [StructLayout(LayoutKind.Sequential)]
        struct HandleInformation
        {
            public FileAttributes Attributes;
            public uint CreatedLow, CreatedHigh, AccessLow, AccessHigh, WrittenLow, WrittenHigh;
            public uint Volume, SizeHigh, SizeLow, Links, IndexHigh, IndexLow;
            public ulong Length { get { return Combine(SizeHigh, SizeLow); } }
            public ulong LastWrite { get { return Combine(WrittenHigh, WrittenLow); } }
            public ulong Created { get { return Combine(CreatedHigh, CreatedLow); } }
            static ulong Combine(uint high, uint low) { return ((ulong)high << 32) | low; }
        }

        [StructLayout(LayoutKind.Sequential)]
        internal struct FileIdentity
        {
            public ulong Volume, Low, High;
            public bool Matches(FileIdentity other) { return Volume == other.Volume && Low == other.Low && High == other.High; }
        }

        // Header of the variable-length FILE_RENAME_INFO record.
        [StructLayout(LayoutKind.Sequential)]
        struct RenameInformation
        {
            public uint Flags;
            public IntPtr RootDirectory;
            public uint FileNameLength;
            public ushort FirstCharacter;
        }

        static readonly int RenameLengthOffset = Marshal.OffsetOf(typeof(RenameInformation), "FileNameLength").ToInt32();
        static readonly int RenameNameOffset = Marshal.OffsetOf(typeof(RenameInformation), "FirstCharacter").ToInt32();
        static readonly int RenameHeaderSize = Marshal.SizeOf(typeof(RenameInformation));

        static string NativePath(string path) { return @"\\?\" + path; }

        static IOException FileError(string message, int code)
        {
            return new IOException(message, new System.ComponentModel.Win32Exception(code));
        }

        static SafeFileHandle OpenLeaf(string path, uint access, uint share)
        {
            var handle = CreateFile(NativePath(path),access,share,IntPtr.Zero,OpenExisting,OpenReparsePoint,IntPtr.Zero);
            if (!handle.IsInvalid) return handle;
            int code = Marshal.GetLastWin32Error();
            handle.Dispose();
            throw FileError("Could not open the rename file.", code);
        }

        static HandleInformation ReadInformation(SafeFileHandle handle)
        {
            HandleInformation information;
            if (!GetFileInformationByHandle(handle, out information))
                throw FileError("Could not read the file information.", Marshal.GetLastWin32Error());
            return information;
        }

        static FileIdentity ReadIdentity(SafeFileHandle handle)
        {
            FileIdentity identity;
            if (!GetFileInformationByHandleEx(handle, FileIdInfo, out identity, Marshal.SizeOf(typeof(FileIdentity))) ||
                (identity.Low == 0 && identity.High == 0))
                throw new IOException("Stable file identity is unavailable.");
            return identity;
        }

        static HandleInformation ReadRegularFile(SafeFileHandle handle)
        {
            var file = ReadInformation(handle);
            if ((file.Attributes & (FileAttributes.Directory|FileAttributes.ReparsePoint)) != 0)
                throw new IOException("A source or destination is no longer a regular file.");
            return file;
        }

        public sealed class Entry
        {
            public string Before { get; private set; }
            public string After { get; private set; }
            internal readonly FileIdentity Identity;
            internal readonly ulong Length, LastWrite, Created;
            internal Entry(string name, string destination, SafeFileHandle handle)
            {
                Before = name;
                After = destination;
                var file = ReadRegularFile(handle);
                Identity = ReadIdentity(handle);
                Length = file.Length;
                LastWrite = file.LastWrite;
                Created = file.Created;
            }

            internal bool Matches(Entry other)
            {
                return Before == other.Before && After == other.After && Identity.Matches(other.Identity) &&
                    Length == other.Length && LastWrite == other.LastWrite && Created == other.Created;
            }
        }

        readonly string folder, source, destination;
        readonly FileIdentity folderIdentity;
        readonly List<Entry> entries;
        public IList<Entry> Entries { get { return entries.AsReadOnly(); } }

        ExtensionRename(string folder, string source, string destination, FileIdentity folderIdentity, List<Entry> entries)
        {
            this.folder = folder;
            this.source = source;
            this.destination = destination;
            this.folderIdentity = folderIdentity;
            this.entries = entries;
        }

        public static bool TryParse(string text, out string source, out string destination)
        {
            source = destination = "";
            if (String.IsNullOrWhiteSpace(text) || text.Length > 256) return false;
            var match = Request.Match(text.Trim());
            if (!match.Success) return false;
            source = match.Groups["from"].Value;
            destination = match.Groups["to"].Value;
            return true;
        }

        static string Normalize(string value, bool optional)
        {
            value = (value ?? "").Trim();
            if (optional && value.Length == 0) return "";
            if (!ValidExtension.IsMatch(value))
                throw new ArgumentException("Use one extension, such as .txt or .log.");
            return "." + value.TrimStart('.');
        }

        sealed class FolderPins : IDisposable
        {
            readonly List<SafeFileHandle> handles = new List<SafeFileHandle>();
            public FileIdentity Identity { get; private set; }

            public FolderPins(string folder)
            {
                var root = Path.GetPathRoot(folder);
                if (root.Length != 3 || root[1] != ':' || new DriveInfo(root).DriveType != DriveType.Fixed)
                    throw new IOException("Select a folder on a local fixed drive.");
                var chain = new Stack<DirectoryInfo>();
                for (var part = new DirectoryInfo(folder); part != null; part = part.Parent) chain.Push(part);
                try {
                    foreach (var part in chain) {
                        // Open the directory itself and keep it pinned while resolving its children.
                        var handle = CreateFile(NativePath(part.FullName),ReadAttributes,ShareRead,IntPtr.Zero,OpenExisting,
                            OpenReparsePoint|BackupSemantics,IntPtr.Zero);
                        handles.Add(handle);
                        if (handle.IsInvalid || (ReadInformation(handle).Attributes &
                            (FileAttributes.Directory|FileAttributes.ReparsePoint)) != FileAttributes.Directory)
                            throw new IOException("Cannot pin this folder. Linked folders are unsupported.");
                    }
                    var leaf = handles[handles.Count-1];
                    var fileSystem = new StringBuilder(32);
                    uint serial, componentLength, flags;
                    if (!GetVolumeInformationByHandleW(leaf,IntPtr.Zero,0,out serial,out componentLength,out flags,
                            fileSystem,(uint)fileSystem.Capacity) ||
                        (fileSystem.ToString() != "NTFS" && fileSystem.ToString() != "ReFS"))
                        throw new IOException("Extension rename requires a local NTFS or ReFS folder.");
                    Identity = ReadIdentity(leaf);
                } catch {
                    Dispose();
                    throw;
                }
            }

            public void Dispose()
            {
                for (int i = handles.Count - 1; i >= 0; --i) handles[i].Dispose();
            }
        }

        public static ExtensionRename Preview(string folder, string source, string destination)
        {
            folder = Path.GetFullPath(folder);
            source = Normalize(source,true);
            destination = Normalize(destination,false);
            using (var pins = new FolderPins(folder))
                return new ExtensionRename(folder,source,destination,pins.Identity,Scan(folder,source,destination));
        }

        static List<Entry> Scan(string folder, string source, string destination)
        {
            var occupied = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var targets = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var entries = new List<Entry>();
            int entryCount = 0;

            foreach (var path in Directory.EnumerateFileSystemEntries(folder)) {
                if (++entryCount > EntryLimit)
                    throw new IOException("Choose a folder with at most 4,096 entries.");
                var name = Path.GetFileName(path);
                occupied.Add(name);
                var attributes = File.GetAttributes(path);
                if ((attributes & (FileAttributes.Directory|FileAttributes.ReparsePoint)) != 0) continue;
                int dot = name.LastIndexOf('.');
                string extension = dot > 0 ? name.Substring(dot) : "";
                if (source.Length > 0 && !String.Equals(source,extension,StringComparison.OrdinalIgnoreCase)) continue;
                if (String.Equals(destination,extension,StringComparison.OrdinalIgnoreCase)) continue;

                string target = (dot > 0 ? name.Substring(0,dot) : name) + destination;
                if (!targets.Add(target))
                    throw new IOException("Multiple files would have the same name. Try filtering by the old extension.");
                using (var handle = OpenLeaf(path,ReadAttributes,ShareRead))
                    entries.Add(new Entry(name,target,handle));
            }

            foreach (var entry in entries)
                if (occupied.Contains(entry.After))
                    throw new IOException("A destination name already exists. Choose another extension.");
            entries.Sort((first,second) => StringComparer.Ordinal.Compare(first.Before,second.Before));
            return entries;
        }

        public string Fingerprint()
        {
            var serialized = new System.Web.Script.Serialization.JavaScriptSerializer {MaxJsonLength=8*1024*1024}
                .Serialize(new {version=2,folder,folderIdentity,source,destination,entries=entries.ConvertAll(entry=>new {
                    entry.Before,entry.After,entry.Identity,entry.Length,entry.LastWrite,entry.Created})});
            using(var sha = System.Security.Cryptography.SHA256.Create())
                return BitConverter.ToString(sha.ComputeHash(System.Text.Encoding.UTF8.GetBytes(serialized)));
        }

        public static string JournalDirectory
        {
            get {
                return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "ReflexCore","rename-history");
            }
        }

        public static int? ConfirmedCount(string taskId)
        {
            if(taskId==null || !Regex.IsMatch(taskId,@"\A[0-9]{17}-[0-9a-f]{32}\z"))return null;
            var file=new FileInfo(Path.Combine(JournalDirectory,taskId+".jsonl"));
            try {
                if(!file.Exists || file.Length>16*1024*1024 || (file.Attributes&FileAttributes.ReparsePoint)!=0)return null;
                int count=0;
                var parser=new System.Web.Script.Serialization.JavaScriptSerializer{MaxJsonLength=16384};
                using(var reader=new StreamReader(new FileStream(file.FullName,FileMode.Open,FileAccess.Read,FileShare.ReadWrite))){
                    for(int records=0;records<=8194;records++){
                        var line=reader.ReadLine();
                        if(line==null)return count;
                        try {
                            var record=parser.Deserialize<Dictionary<string,object>>(line);
                            object schema;
                            if(record==null || !record.TryGetValue("schema",out schema) || !Object.Equals(schema,JournalSchema))
                                return records==0 ? (int?)null : count;
                            if(!record.ContainsKey("action") || !record.ContainsKey("renamed"))return count;
                            if((record["action"] as string)=="renamed" && record["renamed"] is int && (int)record["renamed"]==count+1)count++;
                        } catch(ArgumentException) { return count; } // The last line may be incomplete after a crash.
                          catch(InvalidOperationException) { return count; }
                    }
                }
                return count;
            } catch(IOException) { return null; }
              catch(UnauthorizedAccessException) { return null; }
        }

        sealed class RenameJournal : IDisposable
        {
            readonly FileStream stream;
            readonly System.Web.Script.Serialization.JavaScriptSerializer serializer =
                new System.Web.Script.Serialization.JavaScriptSerializer();

            public RenameJournal(string path)
            {
                stream = new FileStream(path,FileMode.CreateNew,FileAccess.Write,FileShare.Read);
            }

            public void Record(string action, string folder, Entry entry, int count)
            {
                var record = new {
                    schema=JournalSchema,
                    utc=DateTime.UtcNow.ToString("o",System.Globalization.CultureInfo.InvariantCulture),
                    action,folder,
                    before=entry==null?null:entry.Before,
                    after=entry==null?null:entry.After,
                    renamed=count
                };
                byte[] bytes = System.Text.Encoding.UTF8.GetBytes(serializer.Serialize(record) + "\n");
                stream.Write(bytes,0,bytes.Length);
                stream.Flush(true);
            }

            public void Dispose() { stream.Dispose(); }
        }

        public bool Apply(string historyDirectory, out int renamed, out string error)
        {
            return ApplyQueued(historyDirectory,null,()=>false,out renamed,out error);
        }

        public bool ApplyQueued(string historyDirectory,string taskId,Func<bool> cancelled,out int renamed,out string error)
        {
            bool moved;
            return ApplyQueued(historyDirectory,taskId,cancelled,out renamed,out moved,out error);
        }

        public bool ApplyQueued(string historyDirectory,string taskId,Func<bool> cancelled,out int renamed,out bool moved,out string error)
        {
            renamed = 0;
            moved = false;
            error = "";
            if(cancelled())return false;
            if(taskId!=null && !Regex.IsMatch(taskId,@"\A[0-9]{17}-[0-9a-f]{32}\z"))
                throw new ArgumentException("Invalid rename task ID.");
            RenameJournal journal;
            try {
                string history = Path.GetFullPath(historyDirectory).TrimEnd(Path.DirectorySeparatorChar);
                if (String.Equals(folder.TrimEnd(Path.DirectorySeparatorChar),history,StringComparison.OrdinalIgnoreCase))
                    throw new IOException("Cannot rename files in the history folder.");
                Directory.CreateDirectory(history);
                string name = taskId==null ? DateTime.UtcNow.ToString("yyyyMMdd-HHmmss",System.Globalization.CultureInfo.InvariantCulture)
                    + "-" + Guid.NewGuid().ToString("N") + ".jsonl" : taskId+".jsonl";
                journal = new RenameJournal(Path.Combine(history,name));
            } catch (IOException) {
                error = "Could not create the rename log. No files were changed.";
                return false;
            } catch (UnauthorizedAccessException) {
                error = "Could not create the rename log. No files were changed.";
                return false;
            }

            using (journal) {
                try {
                    journal.Record("started",folder,null,renamed);
                    using (var pins = new FolderPins(folder)) {
                        if (!folderIdentity.Matches(pins.Identity))
                            throw new IOException("The approved folder changed. Preview again.");
                        VerifyPreview();
                        foreach (var entry in entries) {
                            if(cancelled()) { error=StopAndRecord(journal,renamed);return false; }
                            var path = Path.Combine(folder,entry.Before);
                            using (var handle = OpenLeaf(path,ReadAttributes|DeleteAccess,ShareRead)) {
                                if (!entry.Matches(new Entry(entry.Before,entry.After,handle)))
                                    throw new IOException("A source file changed.");

                                // Keep the approved file pinned from the intent to the independent readback.
                                journal.Record("intent",null,entry,renamed);
                                if(cancelled()) { error=StopAndRecord(journal,renamed);return false; }
                                string target=Path.Combine(folder,entry.After);
                                MoveLeaf(handle,target);
                                moved=true;
                                using (var readback=OpenLeaf(target,ReadAttributes,ShareRead|ShareDelete)) {
                                    ReadRegularFile(readback);
                                    // The filesystem may restore timestamps associated with a reused name.
                                    if (!entry.Identity.Matches(ReadIdentity(readback)) || !NameAbsent(path))
                                        throw new IOException("Rename readback did not match.");
                                }
                                ++renamed;
                                journal.Record("renamed",null,entry,renamed);
                            }
                        }
                    }
                    journal.Record("completed",null,null,renamed);
                    return true;
                } catch (IOException) {
                    error = StopAndRecord(journal,renamed);
                    return false;
                } catch (UnauthorizedAccessException) {
                    error = StopAndRecord(journal,renamed);
                    return false;
                }
            }
        }

        static void MoveLeaf(SafeFileHandle handle, string target)
        {
            char[] name = NativePath(target).ToCharArray();
            int size = Math.Max(RenameHeaderSize,checked(RenameNameOffset+(name.Length+1)*sizeof(char)));
            var buffer = Marshal.AllocHGlobal(size);
            try {
                // Zero flags (no replacement), the root handle and the UTF-16 terminator.
                Marshal.Copy(new byte[size],0,buffer,size);
                Marshal.WriteInt32(buffer,RenameLengthOffset,name.Length*sizeof(char));
                Marshal.Copy(name,0,IntPtr.Add(buffer,RenameNameOffset),name.Length);
                if (!SetFileInformationByHandle(handle,FileRenameInfo,buffer,size))
                    throw FileError("Could not move the approved file.", Marshal.GetLastWin32Error());
            } finally { Marshal.FreeHGlobal(buffer); }
        }

        // Reuse the pinned local parent chain and the full Windows file ID.
        // Attribute access comes first. Never read a replacement's contents.
        internal static string InspectPublishedText(string path, string binding, string seal)
        {
            if (seal == "-" || path.Substring(2).Contains(":")) return "unknown";
            try {
                using (var pins = new FolderPins(Path.GetDirectoryName(path)))
                using (var pin = CreateFile(NativePath(path), ReadAttributes, ShareRead, IntPtr.Zero,
                       OpenExisting, OpenReparsePoint | BackupSemantics, IntPtr.Zero)) {
                    if (pin.IsInvalid)
                        return Marshal.GetLastWin32Error() == ErrorFileNotFound ? "missing" : "unknown";
                    var info = ReadRegularFile(pin);
                    const FileAttributes recall = (FileAttributes)(0x40000 | 0x400000);
                    if (info.Created == 0 || info.Links != 1 ||
                        (info.Attributes & (FileAttributes.Offline | recall)) != 0) return "unknown";
                    var id = ReadIdentity(pin);
                    using (var sha = System.Security.Cryptography.SHA256.Create())
                    using (var data = new MemoryStream())
                    using (var writer = new BinaryWriter(data)) {
                        writer.Write(Encoding.ASCII.GetBytes(binding));
                        writer.Write(id.Volume);
                        writer.Write(id.Low);
                        writer.Write(id.High);
                        writer.Write(info.Created);
                        byte[] identity = sha.ComputeHash(data.ToArray());
                        string token = BitConverter.ToString(identity).Replace("-","").ToLowerInvariant();
                        if (!seal.StartsWith(token, StringComparison.Ordinal)) return "replaced";
                        if (info.Length > 8192) return "changed";
                        const uint genericRead = 0x80000000;
                        using (var handle = OpenLeaf(path, genericRead, ShareRead)) {
                            if (!id.Matches(ReadIdentity(handle)) || ReadRegularFile(handle).Created != info.Created)
                                return "unknown";
                            using (var file = new FileStream(handle, FileAccess.Read))
                            using (var reader = new BinaryReader(file)) {
                                byte[] bytes = reader.ReadBytes(8193);
                                if ((ulong)bytes.Length != info.Length) return "unknown";
                                data.SetLength(0);
                                writer.Write(identity);
                                writer.Write(bytes);
                                string content = BitConverter.ToString(sha.ComputeHash(data.ToArray())).Replace("-","").ToLowerInvariant();
                                return token + content == seal ? "matched" : "changed";
                            }
                        }
                    }
                }
            } catch (IOException) { return "unknown"; }
            catch (UnauthorizedAccessException) { return "unknown"; }
            catch (System.Security.SecurityException) { return "unknown"; }
            catch (System.Security.Cryptography.CryptographicException) { return "unknown"; }
            catch (ArgumentException) { return "unknown"; }
            catch (NotSupportedException) { return "unknown"; }
        }

        static bool NameAbsent(string path)
        {
            using (var handle = CreateFile(NativePath(path),ReadAttributes,ShareRead|ShareDelete,IntPtr.Zero,
                OpenExisting,OpenReparsePoint|BackupSemantics,IntPtr.Zero)) {
                return handle.IsInvalid && Marshal.GetLastWin32Error()==ErrorFileNotFound;
            }
        }

        static string StopAndRecord(RenameJournal journal, int renamed)
        {
            const string incomplete = "The rename log could not be completed. Inspect the folder before retrying.";
            try {
                journal.Record("stopped",null,null,renamed);
                return "Stopped at the first file or log error. Check the log and preview again.";
            } catch (IOException) { return incomplete; }
              catch (UnauthorizedAccessException) { return incomplete; }
        }

        void VerifyPreview()
        {
            var current = Scan(folder,source,destination);
            if (current.Count != entries.Count) throw new IOException("Folder contents changed. Preview again.");
            for (int i = 0; i < entries.Count; ++i) {
                if (!entries[i].Matches(current[i]))
                    throw new IOException("Folder contents changed. Preview again.");
            }
        }
    }
}
