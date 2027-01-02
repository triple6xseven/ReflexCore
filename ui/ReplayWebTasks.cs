using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class ReplayDesk
    {
        sealed partial class TaskPanel
        {
            readonly UniformGrid gallery = new() { Visibility = Visibility.Collapsed, Rows = 1 };
            string lastPhoto;

            void ClearGallery()
            {
                gallery.Children.Clear();
                gallery.Visibility = Visibility.Collapsed;
            }

            bool PreviewWeb()
            {
                if (request.Intent == ReplayIntent.Photos)
                {
                    status.Text = $"Photo search   ·   “{request.Query}”";
                    detail.Text = "Search sends only this phrase to Openverse. Choose up to three CC0 photos from Flickr before saving.";
                    apply.Content = "Search Openverse";
                }
                else if (request.Intent == ReplayIntent.RedditDraft)
                {
                    status.Text = $"Reddit draft   ·   {request.Query}";
                    detail.Text = "Opens Reddit in your default browser. This title will be in the URL and browser history. Check your account and community there. Posting is manual.";
                    apply.Content = "Open Reddit with this title";
                }
                else return false;
                apply.Visibility = Visibility.Visible;
                return true;
            }

            void Confirm()
            {
                if (!desk.CanSwitch || request == null || ask.Text != draft) return;
                if (request.Intent == ReplayIntent.Photos) { Photos(); return; }
                if (request.Intent != ReplayIntent.RedditDraft) { Run(true); return; }
                try
                {
                    var url = "https://www.reddit.com/submit?type=TEXT&title=" + Uri.EscapeDataString(request.Query);
                    using var app = Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
                    status.Text = "Sent to your browser";
                    detail.Text = "Check that the title was filled in. Replay did not submit the post.";
                    apply.Visibility = Visibility.Collapsed;
                }
                catch (Exception) { detail.Text = "Could not open Reddit. Check your default browser."; }
            }

            ReplayPhoto[] Chosen() => gallery.Children.OfType<CheckBox>().Where(c => c.IsChecked == true)
                .Select(c => (ReplayPhoto)c.Tag).ToArray();

            void PhotoSelection()
            {
                int count = Chosen().Length;
                apply.IsEnabled = count > 0;
                apply.Content = count == 0 ? "Select photos to save" : count == 1 ? "Save 1 photo" : $"Save {count} photos";
            }

            void Display(ReplayPhoto[] photos)
            {
                ClearGallery();
                foreach (var photo in photos)
                {
                    var tile = new StackPanel();
                    tile.Children.Add(new Image { Source = photo.Image, Height = 90, MaxWidth = 136, Stretch = Stretch.Uniform });
                    Space(tile, Detail($"{photo.Width} × {photo.Height}"), 4);
                    var box = new CheckBox { Content = tile, Tag = photo, IsChecked = false, Margin = new Thickness(3) };
                    AutomationProperties.SetName(box, $"Photo {gallery.Children.Count + 1}, {photo.Width} by {photo.Height}");
                    box.Click += (_, _) => PhotoSelection();
                    gallery.Children.Add(box);
                }
                gallery.Visibility = photos.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
                status.Text = photos.Length == 0 ? "No usable preview" : $"Choose photos   ·   {request.Query}";
                detail.Text = photos.Length == 0 ? "Try a different search or check your connection." :
                    "CC0 on Openverse   ·   Originals from Flickr   ·   Existing files are kept.";
                if (photos.Length > 0) PhotoSelection();
                apply.Visibility = Visibility.Visible;
            }

            async void Photos()
            {
                bool save = gallery.Children.Count > 0;
                var selected = Chosen();
                if (save && selected.Length == 0) return;
                using var job = StartJob();
                int saved = 0, matched = 0, attempted = 0;
                string failure = null;
                try
                {
                    if (!save)
                    {
                        status.Text = $"Searching Openverse   ·   {request.Query}";
                        detail.Text = "Reading previews. No files written.";
                        var photos = await ReplayPhoto.Search(request.Query, job.Token);
                        if (Current(job)) Display(photos);
                        return;
                    }
                    var folder = ReplayFilePlan.Folder(to.Text);
                    OrdinaryFile.WithFolder(folder, false, _ => folder);
                    foreach (var photo in selected)
                    {
                        if (job.IsCancellationRequested || !Current(job)) break;
                        status.Text = $"Checking photo {++attempted} of {selected.Length}…";
                        detail.Text = "Media Hunter checks image format, dimensions and file contents.";
                        bool confirmed = false;
                        var message = await SaveReviewedImage(desk.studio.projectRoot, photo.Url,
                            photo.Output(folder), photo.Width, photo.Height, job.Token, evt =>
                            {
                                if (evt == OperationalEvent.MediaSaved) { saved++; confirmed = true; }
                                if (evt == OperationalEvent.MediaDuplicate) { matched++; confirmed = true; }
                            });
                        if (!confirmed) failure = message;
                        else lastPhoto = photo.Output(folder);
                    }
                    if (!Current(job)) return;
                    status.Text = (job.IsCancellationRequested ? "Stopped   ·   " : "") +
                        $"{saved} saved   ·   {matched} already present   ·   {selected.Length - saved - matched} unconfirmed";
                    detail.Text = failure ?? (saved + matched > 0 ? $"Verified in {folder}" : "No new file confirmed.");
                    ClearGallery();
                    if (lastPhoto != null)
                    {
                        show.IsEnabled = true;
                        show.Visibility = Visibility.Visible;
                    }
                }
                catch (Exception)
                {
                    if (!Current(job)) return;
                    status.Text = job.IsCancellationRequested ? "Stopped" : save ? "Save incomplete" : "Search unavailable";
                    detail.Text = save ? $"{saved} saved, {matched} already present. Check the destination before retrying." :
                        "Try again later. Openverse may temporarily limit searches.";
                    apply.Visibility = Visibility.Visible;
                }
                finally { EndJob(job); }
            }
        }
    }
}
