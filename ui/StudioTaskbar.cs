using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;

// Also compiled by the .NET Framework installer and shortcut tool.
namespace ReflexCore.Studio
{
    public static class StudioTaskbar
    {
        public const string AppId = "ReflexCore.Studio";
        static readonly Guid AppProperties = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3");

        [StructLayout(LayoutKind.Sequential, Pack = 4)]
        struct PropertyKey
        {
            internal Guid Format;
            internal uint Id;
        }

        [StructLayout(LayoutKind.Explicit, Size = 24)]
        struct PropertyValue
        {
            [FieldOffset(0)] internal ushort Type;
            [FieldOffset(8)] internal IntPtr Text;
        }

        [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        interface IPropertyStore
        {
            uint GetCount();
            void GetAt(uint index, out PropertyKey key);
            void GetValue(ref PropertyKey key, out PropertyValue value);
            void SetValue(ref PropertyKey key, ref PropertyValue value);
            void Commit();
        }

        [DllImport("shell32.dll", PreserveSig = false)]
        static extern void SHGetPropertyStoreForWindow(IntPtr window, ref Guid iid,
            [MarshalAs(UnmanagedType.Interface)] out IPropertyStore store);

        [DllImport("shell32.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
        static extern int SetCurrentProcessExplicitAppUserModelID(string id);

        [DllImport("ole32.dll")]
        static extern int PropVariantClear(ref PropertyValue value);

        public static void RegisterProcess()
        {
            int hr = SetCurrentProcessExplicitAppUserModelID(AppId);
            if (hr < 0) System.Diagnostics.Trace.TraceWarning("ReflexCore process identity (0x{0:X8}).", hr);
        }

        static void Set(IPropertyStore store, uint id, string text)
        {
            var key = new PropertyKey { Format = AppProperties, Id = id };
            var value = new PropertyValue { Type = 31, Text = Marshal.StringToCoTaskMemUni(text) };
            try { store.SetValue(ref key, ref value); }
            finally { Marshal.FreeCoTaskMem(value.Text); }
        }

        static string ReadId(IPropertyStore store)
        {
            var key = new PropertyKey { Format = AppProperties, Id = 5 };
            PropertyValue value;
            store.GetValue(ref key, out value);
            try
            {
                if (value.Type == 0) return "";
                if (value.Type != 31) throw new InvalidDataException("Unexpected shell identity type.");
                return Marshal.PtrToStringUni(value.Text) ?? "";
            }
            finally { PropVariantClear(ref value); }
        }

        // The caller already owns and has checked the launch target. Never repurpose a foreign identity.
        static string Shortcut(string file, bool write)
        {
            if (!String.Equals(Path.GetExtension(file), ".lnk", StringComparison.OrdinalIgnoreCase) ||
                (File.GetAttributes(file) & FileAttributes.ReparsePoint) != 0)
                throw new IOException("Expected an ordinary Windows shortcut.");
            object link = Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("00021401-0000-0000-C000-000000000046")));
            try
            {
                IPersistFile persist = (IPersistFile)link;
                persist.Load(Path.GetFullPath(file), write ? 2 : 0);
                var store = (IPropertyStore)link;
                string current = ReadId(store);
                if (!write || current == AppId) return current;
                if (current.Length != 0) throw new IOException("The shortcut belongs to another application.");
                Set(store, 5, AppId);
                persist.Save(null, true);
                return AppId;
            }
            finally { Marshal.FinalReleaseComObject(link); }
        }

        public static string ReadShortcut(string file) { return Shortcut(file, false); }

        public static void RegisterShortcut(string file)
        {
            Shortcut(file, true);
            if (ReadShortcut(file) != AppId) throw new IOException("Could not verify the Studio shortcut.");
        }

        internal static void Register(IntPtr window, string projectRoot)
        {
            if (string.IsNullOrEmpty(projectRoot) || window == IntPtr.Zero) return;
            string launcher = Path.Combine(projectRoot, "ReflexCore.exe");
            if (!File.Exists(launcher)) return;
            IPropertyStore store = null;
            try
            {
                Guid iid = typeof(IPropertyStore).GUID;
                SHGetPropertyStoreForWindow(window, ref iid, out store);
                Set(store, 2, "\"" + launcher + "\"");
                Set(store, 3, launcher + ",0");
                Set(store, 4, "ReflexCore Studio");
                Set(store, 5, AppId);
                store.Commit();
            }
            catch (COMException error)
            {
                System.Diagnostics.Trace.TraceWarning("ReflexCore taskbar registration failed (0x{0:X8}).", error.ErrorCode);
            }
            finally
            {
                if (store != null) Marshal.ReleaseComObject(store);
            }
        }
    }
}
