using ReflexCore.Vision;
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;

namespace ReflexCore.Studio;

// Both pages run the same stop and failure checks, including on idle ticks.
// Only the page owns its controls, detector or OCR reader and terminal log.
internal sealed partial class VisionPreview
{
    internal void Refresh(DateTime since, Action update, Action<string, OperationalEvent> finish)
    {
        OperationalEvent? failure;
        string message;
        try
        {
            if (StopRequested(since))
            {
                failure = OperationalEvent.VisionGlobalStop;
                message = "Capture stopped by global stop.";
            }
            else
            {
                failure = Session.State switch
                {
                    VisionCaptureState.SourceLost => OperationalEvent.VisionSourceLost,
                    VisionCaptureState.Unsupported => OperationalEvent.VisionUnsupported,
                    VisionCaptureState.AccessDenied => OperationalEvent.VisionAccessDenied,
                    VisionCaptureState.Unresponsive => OperationalEvent.VisionUnresponsive,
                    VisionCaptureState.Stopped or VisionCaptureState.ProtocolError => OperationalEvent.VisionProtocolError,
                    _ => null
                };
                if (!failure.HasValue) { update(); return; }
                message = Session.Status;
            }
        }
        catch (Exception ex) when (ex is IOException || ex is InvalidOperationException ||
            ex is Win32Exception || ex is UnauthorizedAccessException || ex is ArgumentException || ex is COMException)
        {
            failure = OperationalEvent.VisionProtocolError;
            message = "Capture interrupted. Refresh the list and select a visible window again.";
        }
        finish(message, failure.Value);
    }
}
