using System;
using System.Threading;
using Route = ReflexCore.Studio.NativeRequest.Route;

namespace ReflexCore.Studio;

// Public contract used by both Studio and the Control Center. This adapter can
// only dispatch folder operations and knows the folder progress vocabulary.
public static class FolderWorker
{
    public static string Request(string root, string command, string json, CancellationToken token,
        IProgress<FolderInspectionStage> progress, out string error)
    {
        error = null;
        Route? route = command switch
        {
            "handoff --suggest-checklist" => Route.Checklist,
            "handoff --inspect-folder" => Route.InspectFolder,
            "handoff --preview-selection" => Route.PreviewSelection,
            "handoff --check-folder" => Route.CheckFolder,
            _ => null
        };
        if (!route.HasValue) return null;
        bool Report(string line)
        {
            FolderInspectionStage? stage = line switch
            {
                "reflexcore-inspection-progress:planning" => FolderInspectionStage.Planning,
                "reflexcore-inspection-progress:verifying" => FolderInspectionStage.Verifying,
                "reflexcore-inspection-progress:replanning" => FolderInspectionStage.Replanning,
                _ => null
            };
            if (stage.HasValue && !token.IsCancellationRequested) progress?.Report(stage.Value);
            return stage.HasValue;
        }
        return NativeRequest.Run(root, route.Value, json, token, Report, out error);
    }
}
