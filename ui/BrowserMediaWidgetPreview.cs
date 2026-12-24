using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;
using System.Windows.Threading;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class MediaWidget
    {
        sealed partial class Row : INotifyPropertyChanged
        {
            public MediaQueueJob Selection => job;
            public ImageSource Thumbnail { get; private set; }
            public string PreviewLabel { get; private set; } = "";
            public event PropertyChangedEventHandler PropertyChanged;

            public void SetPreview(ImageSource image, bool failed = false)
            {
                string label = failed ? "—" : "";
                if (Thumbnail == image && PreviewLabel == label) return;
                Thumbnail = image;
                PreviewLabel = label;
                PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Thumbnail)));
                PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(PreviewLabel)));
            }
        }

        // At most fifty retained jobs, each with at most 96 x 64 PBGRA pixels.
        // A missing file also gets a cache entry to avoid retrying it on every poll.
        readonly Dictionary<(string, string, int, int, int), ImageSource> pictures = new();
        readonly DataGridTemplateColumn thumbnails = new() {
            Header = "Thumbnails", Width = new DataGridLength(102), MinWidth = 52, CanUserSort = false, Visibility = Visibility.Collapsed
        };
        readonly DispatcherTimer pendingPreviews = new() { Interval = TimeSpan.FromMilliseconds(160) };
        CancellationTokenSource previewWork;
        bool previewDirty;

        static (string, string, int, int, int) PreviewKey(MediaQueueJob job) =>
            (job.Id, job.Name, job.Bytes, job.Width, job.Height);

        void InstallThumbnailColumn(Dictionary<string, object> saved)
        {
            var grid = new FrameworkElementFactory(typeof(Grid));
            grid.SetValue(HeightProperty, 44.0);
            var image = new FrameworkElementFactory(typeof(Image));
            image.SetBinding(Image.SourceProperty, new Binding(nameof(Row.Thumbnail)));
            image.SetValue(Image.StretchProperty, Stretch.Uniform);
            image.SetValue(ToolTipProperty, "Saved image at last check. Refresh to check the file again.");
            grid.AppendChild(image);
            var label = new FrameworkElementFactory(typeof(TextBlock));
            label.SetBinding(TextBlock.TextProperty, new Binding(nameof(Row.PreviewLabel)));
            label.SetValue(VerticalAlignmentProperty, VerticalAlignment.Center);
            label.SetValue(HorizontalAlignmentProperty, HorizontalAlignment.Center);
            label.SetValue(ToolTipProperty, "Preview unavailable. Refresh to check the saved file.");
            grid.AppendChild(label);
            thumbnails.CellTemplate = new DataTemplate { VisualTree = grid };
            if (WidgetSettings.Bool(saved, "Thumbnails")) thumbnails.Visibility = Visibility.Visible;
            table.Columns.Insert(1, thumbnails);
            pendingPreviews.Tick += (_, _) => { pendingPreviews.Stop(); _ = FillThumbnails(); };
            table.LoadingRow += (_, _) => ScheduleThumbnails();
            table.AddHandler(ScrollViewer.ScrollChangedEvent, new ScrollChangedEventHandler((_, _) => ScheduleThumbnails()));
            table.IsVisibleChanged += (_, _) => { if (table.IsVisible) ScheduleThumbnails(); else ClearThumbnails(); };
            StateChanged += (_, _) => { if (WindowState == WindowState.Minimized) ClearThumbnails(); else ScheduleThumbnails(); };
        }

        bool CanPreview => !closed && !suppressed && mode == 0 && table.IsVisible &&
            WindowState != WindowState.Minimized && thumbnails.Visibility == Visibility.Visible;

        void ScheduleThumbnails()
        {
            if (!CanPreview) return;
            if (previewWork != null) { previewDirty = true; return; }
            pendingPreviews.Stop();
            pendingPreviews.Start();
        }

        void ClearThumbnails()
        {
            pendingPreviews.Stop();
            previewDirty = false;
            previewWork?.Cancel();
            pictures.Clear();
            ReleasePreviewScratch();
            foreach (var row in rows) row.SetPreview(null);
        }

        // Pure scratch, never retained preview authority or references.
        // Reuse storage while a cache is present; clear entries every time.
        HashSet<(string, string, int, int, int)> validPreviewKeys;
        List<(string, string, int, int, int)> stalePreviewKeys;

        void ReleasePreviewScratch()
        {
            validPreviewKeys = null;
            stalePreviewKeys = null;
        }

        void TrimThumbnails(MediaQueueJob[] jobs)
        {
            if (pictures.Count == 0) { ReleasePreviewScratch(); return; }
            var valid = validPreviewKeys ??= new();
            var stale = stalePreviewKeys;
            try
            {
                foreach (var job in jobs)
                    if (job.Status == "verified") valid.Add(PreviewKey(job));
                foreach (var key in pictures.Keys)
                    if (!valid.Contains(key))
                    {
                        stale ??= stalePreviewKeys = new();
                        stale.Add(key);
                    }
                if (stale != null)
                    foreach (var key in stale) pictures.Remove(key);
            }
            finally
            {
                // Both collections contain strings from report/cache keys.
                // Keep capacity only, not references from prior snapshots.
                valid.Clear();
                stale?.Clear();
            }
            if (pictures.Count == 0) ReleasePreviewScratch();
        }

        bool OnScreen(Row row)
        {
            if (!CanPreview || row.Status != "verified" || !rows.Contains(row)) return false;
            var cell = thumbnails.GetCellContent(row);
            if (cell == null || !cell.IsVisible || !cell.IsDescendantOf(table)) return false;
            var p = cell.TranslatePoint(new Point(), table);
            return p.Y + cell.ActualHeight > 0 && p.Y < table.ActualHeight &&
                p.X + cell.ActualWidth > 0 && p.X < table.ActualWidth;
        }

        async Task FillThumbnails()
        {
            if (!CanPreview || previewWork != null) return;
            using var batch = new CancellationTokenSource();
            previewWork = batch;
            try
            {
                foreach (var row in table.Items.OfType<Row>().ToArray())
                {
                    if (batch.IsCancellationRequested || !CanPreview) return;
                    if (!OnScreen(row)) continue;
                    var key = PreviewKey(row.Selection);
                    if (!pictures.TryGetValue(key, out var image))
                    {
                        try { image = await ShelfInventory.DownloadPreview(root, row.Selection, batch.Token); }
                        catch (Exception ex) when (BrowserCheckError(ex) || ex is FormatException) { image = null; }
                        if (batch.IsCancellationRequested || !CanPreview) return;
                        if (!rows.Contains(row)) continue;
                        pictures[key] = image;
                    }
                    if (OnScreen(row)) row.SetPreview(image, image == null);
                }
            }
            finally
            {
                previewWork = null;
                if (previewDirty) { previewDirty = false; ScheduleThumbnails(); }
            }
        }
    }
}
