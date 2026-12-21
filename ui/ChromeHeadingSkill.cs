using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Pipes;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    const string ChromeHeadingSchema = "reflexcore.chrome.heading.v1";
    const string ChromeHeadingPipe = "ReflexCore.Chrome.Heading.";
    const int ChromeFrameLimit = 1024;
    Action stopChromeHeading;

    void AddChromeHeadingSkill(StackPanel content)
    {
        var panel = new StackPanel();
        var section = new Expander { Header = "Find a heading in Chrome", Content = panel };
        var heading = new TextBox { MaxLength = 100, MinHeight = 32 };
        heading.SetResourceReference(StyleProperty, "LivingInput");
        AutomationProperties.SetName(heading, "Exact Chrome heading");
        var code = new TextBox { IsReadOnly = true, Visibility = Visibility.Collapsed };
        code.SetResourceReference(StyleProperty, "LivingInput");
        AutomationProperties.SetName(code, "Chrome pairing code");
        var status = Detail("");
        AutomationProperties.SetName(status, "Chrome task status");
        AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
        CancellationTokenSource active = null;
        var buttons = new WrapPanel();
        Button launch = null;
        var cancel = LivingButton("Cancel Chrome task", () => active?.Cancel());
        cancel.Margin = new Thickness(8, 0, 0, 0);
        void Sync()
        {
            launch.IsEnabled = active == null && !String.IsNullOrWhiteSpace(heading.Text);
            cancel.IsEnabled = active != null;
            heading.IsEnabled = active == null;
        }
        launch = LivingButton("Start Chrome task", async () =>
        {
            var query = heading.Text.Trim();
            if (active != null || query.Length == 0) return;
            foreach (char character in query)
            {
                if (!Char.IsControl(character)) continue;
                status.Text = "Enter a single Chrome heading.";
                return;
            }
            using var task = new CancellationTokenSource(TimeSpan.FromSeconds(60));
            active = task;
            Sync();
            try
            {
                string pairing = Guid.NewGuid().ToString("N");
                using var server = OpenChromeHeadingPipe(pairing);
                using var stopped = task.Token.Register(() => server.Dispose());
                headingCodeDigest = ChromeCodeDigest(pairing);
                code.Text = pairing;
                code.Visibility = Visibility.Visible;
                status.Text = "In the Chrome extension on your local page, paste this code and select Run Studio task.";
                var result = await ReadChromeHeadingResult(server, pairing, query, task.Token);
                task.Token.ThrowIfCancellationRequested();
                status.Text = result switch
                {
                    "highlighted" => "Chrome confirmed the heading highlight.",
                    "not_found" => "The heading was not found on the bound page.",
                    "ambiguous" => "More than one heading matched. Nothing was highlighted.",
                    "stopped" => "The Chrome observation stopped. No highlight was confirmed.",
                    _ => "Chrome could not confirm a highlight."
                };
            }
            catch (Exception error) when (error is IOException or InvalidDataException or OperationCanceledException or
                UnauthorizedAccessException or InvalidOperationException or ArgumentException)
            {
                status.Text = task.IsCancellationRequested ? "Chrome task cancelled or expired." :
                    "The Chrome connection closed. No highlight was confirmed.";
            }
            finally
            {
                active = null;
                code.Clear();
                code.Visibility = Visibility.Collapsed;
                Sync();
            }
        });
        stopChromeHeading = () => active?.Cancel();
        section.IsVisibleChanged += (_, _) => { if (!section.IsVisible) active?.Cancel(); };
        section.Collapsed += (_, _) => active?.Cancel();
        Closed += (_, _) => active?.Cancel();
        heading.TextChanged += (_, _) => Sync();
        buttons.Children.Add(launch);
        buttons.Children.Add(cancel);
        Space(panel, Detail("Use the exact heading on a local Chrome test page. This requires the ReflexCore Local Page extension and its native host."), 4);
        Space(panel, heading, 4);
        Space(panel, buttons, 4);
        Space(panel, code, 4);
        Space(panel, status, 4);
        Space(content, section, 4);
        Sync();
    }

    static NamedPipeServerStream OpenChromeHeadingPipe(string pairing) => OpenCurrentUserPipe(ChromeHeadingPipe + pairing);

    static NamedPipeServerStream OpenCurrentUserPipe(string name)
    {
        using var user = WindowsIdentity.GetCurrent();
        var security = new PipeSecurity();
        security.SetAccessRuleProtection(true, false);
        security.AddAccessRule(new PipeAccessRule(new SecurityIdentifier(WellKnownSidType.NetworkSid, null),
            PipeAccessRights.FullControl, AccessControlType.Deny));
        security.AddAccessRule(new PipeAccessRule(user.User, PipeAccessRights.FullControl, AccessControlType.Allow));
        return new NamedPipeServerStream(name, PipeDirection.InOut, 1,
            PipeTransmissionMode.Byte, PipeOptions.Asynchronous, 4096, 4096, security);
    }

    static async Task<string> ReadChromeHeadingResult(NamedPipeServerStream pipe, string pairing, string query, CancellationToken token)
    {
        await pipe.WaitForConnectionAsync(token);
        var json = new JavaScriptSerializer { MaxJsonLength = ChromeFrameLimit, RecursionLimit = 4 };
        var claim = await ReadChromeHeadingRequest(pipe, json, pairing, token);
        if (claim.Count != 2 || !Equals(claim["operation"], "claim"))
            throw new InvalidDataException("Expected a Chrome heading claim.");
        await WriteChromeFrame(pipe, json, new { schema = ChromeHeadingSchema, query }, token);
        var next = await ReadChromeHeadingRequest(pipe, json, pairing, token);
        bool authorized = next.Count == 2 && Equals(next["operation"], "authorize");
        if (authorized)
        {
            await WriteChromeFrame(pipe, json, new { schema = ChromeHeadingSchema, authorized = true }, token);
            next = await ReadChromeHeadingRequest(pipe, json, pairing, token);
        }
        if (next.Count != 3 || !Equals(next["operation"], "complete") ||
            !next.TryGetValue("outcome", out var value) || value is not string outcome ||
            outcome is not ("highlighted" or "ambiguous" or "not_found" or "unconfirmed" or "stopped") ||
            (outcome == "highlighted" && !authorized))
            throw new InvalidDataException("Invalid Chrome heading outcome.");
        await WriteChromeFrame(pipe, json, new { schema = ChromeHeadingSchema, accepted = true }, token);
        return outcome;
    }

    static async Task<Dictionary<string, object>> ReadChromeHeadingRequest(Stream stream, JavaScriptSerializer json,
        string pairing, CancellationToken token)
    {
        var request = await ReadChromeFrame(stream, json, token);
        if (!request.TryGetValue("code", out var code) || !Equals(code, pairing) || !request.ContainsKey("operation"))
            throw new InvalidDataException("Invalid Chrome heading pairing.");
        return request;
    }

    static async Task<Dictionary<string, object>> ReadChromeFrame(Stream stream, JavaScriptSerializer json,
        CancellationToken token)
    {
        var header = new byte[4];
        await ReadChromeHeadingBytes(stream, header, token);
        int length = BitConverter.ToInt32(header, 0);
        if (length < 1 || length > ChromeFrameLimit) throw new InvalidDataException("Invalid Chrome heading frame.");
        var payload = new byte[length];
        await ReadChromeHeadingBytes(stream, payload, token);
        var request = json.Deserialize<Dictionary<string, object>>(new UTF8Encoding(false, true).GetString(payload));
        return request ?? throw new InvalidDataException("Missing Chrome message.");
    }

    static async Task ReadChromeHeadingBytes(Stream stream, byte[] bytes, CancellationToken token)
    {
        for (int offset = 0; offset < bytes.Length;)
        {
            int count = await stream.ReadAsync(bytes, offset, bytes.Length - offset, token);
            if (count == 0) throw new EndOfStreamException("The Chrome heading connection closed.");
            offset += count;
        }
    }

    static async Task WriteChromeFrame(Stream stream, JavaScriptSerializer json, object reply, CancellationToken token)
    {
        token.ThrowIfCancellationRequested();
        byte[] bytes = Encoding.UTF8.GetBytes(json.Serialize(reply));
        var header = BitConverter.GetBytes(bytes.Length);
        await stream.WriteAsync(header, 0, header.Length, token);
        await stream.WriteAsync(bytes, 0, bytes.Length, token);
        await stream.FlushAsync(token);
    }
}
