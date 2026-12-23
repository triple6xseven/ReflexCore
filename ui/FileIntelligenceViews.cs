using System;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Input;
using Forms = System.Windows.Forms;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    sealed partial class FileWorkspace
    {
        static TextBox FileInput(string label, double width, int length)
        {
            var input = new TextBox { MinWidth = width, MaxLength = length };
            input.SetResourceReference(StyleProperty, "LivingInput");
            AutomationProperties.SetName(input, label);
            return input;
        }

        static FrameworkElement FileField(string label, Control input) => new StackPanel
        {
            Margin = new Thickness(0, 0, 10, 6),
            Children = { Detail(label, 12), input }
        };

        Button FileButton(WrapPanel bar, string label, Action click, bool primary = false)
        {
            var button = studio.LivingButton(label, click, primary);
            button.Margin = new Thickness(0, 0, 7, 5);
            bar.Children.Add(button);
            return button;
        }

        FrameworkElement Build()
        {
            var frame = new DockPanel { Margin = new Thickness(20, 6, 20, 14) };
            var header = new StackPanel();
            var scopeBar = new WrapPanel();
            scopes.DisplayMemberPath = "root";
            AutomationProperties.SetName(scopes, "Indexed scope");
            scopes.SelectionChanged += (_, _) => ChooseScope();
            scopeBar.Children.Add(FileField("Indexed scope", scopes));
            var buttons = new WrapPanel { VerticalAlignment = VerticalAlignment.Bottom };
            var enrollment = BuildScopeEnrollment(out var chooseFolder);
            add = FileButton(buttons, "Choose folder…", chooseFolder, true);
            enrollment.SetBinding(IsEnabledProperty, new Binding(nameof(Button.IsEnabled)) { Source = add });
            refresh = FileButton(buttons, "Refresh scope", () => _ = RefreshScope());
            stopIndex = FileButton(buttons, "Stop indexing", StopIndex);
            scopeBar.Children.Add(buttons);
            scopeBar.Children.Add(studio.Pill("Read-only source access", "Accent"));
            header.Children.Add(scopeBar);
            Space(header, enrollment, 6);
            AutomationProperties.SetLiveSetting(scopeState, AutomationLiveSetting.Polite);
            AutomationProperties.SetLiveSetting(status, AutomationLiveSetting.Polite);
            AutomationProperties.SetLiveSetting(indexing, AutomationLiveSetting.Polite);
            AutomationProperties.SetLiveSetting(monitorProgress, AutomationLiveSetting.Polite);
            AutomationProperties.SetName(indexProgress, "Indexing progress");
            indexProgress.ToolTip = "The total is discovered during the scan. A percent or finish time is not yet available.";
            indexProgress.SetResourceReference(Control.ForegroundProperty, "Accent");
            header.Children.Add(scopeState);
            header.Children.Add(indexInfo);
            Space(header, BuildMonitoringControls(), 4);
            Space(header, indexProgress, 2);
            header.Children.Add(indexing);
            header.Children.Add(monitorProgress);
            header.Children.Add(status);

            var sectionBar = new WrapPanel { Margin = new Thickness(0, 8, 0, 2) };
            string[] names = { "Search", "Storage", "Activity", "Statistics & Settings", "Content", "What changed?" };
            for (int i = 0; i < names.Length; i++)
            {
                int index = i;
                sections[i] = FileButton(sectionBar, names[i], () => ShowSection(index), i == 0);
            }
            header.Children.Add(sectionBar);
            DockPanel.SetDock(header, Dock.Top);
            frame.Children.Add(header);
            views[0] = BuildSearch();
            views[1] = BuildStorage();
            views[2] = InformationView("Index activity", scanSummary, liveActivityText);
            views[3] = BuildStatistics();
            views[ContentSection] = BuildContentSearch();
            views[DeltaSection] = BuildDelta();
            sectionView.Content = views[0];
            frame.Children.Add(sectionView);
            UpdateControls();
            return frame;
        }

        FrameworkElement BuildSearch()
        {
            var search = new DockPanel { Margin = new Thickness(10) };
            var top = new StackPanel();
            var searchName = new StackPanel { MaxWidth = 460, HorizontalAlignment = HorizontalAlignment.Stretch };
            searchName.Children.Add(Detail("Search by name", 12));
            searchName.Children.Add(name);
            top.Children.Add(searchName);

            var advanced = new WrapPanel();
            advanced.Children.Add(FileField("Extension", extension));
            advanced.Children.Add(FileField("Type", kind));
            exact.Margin = new Thickness(0, 11, 0, 0);
            exact.SetResourceReference(Control.ForegroundProperty, "Text");
            advanced.Children.Add(exact);
            AutomationProperties.SetName(kind, "File type filter");
            advanced.Children.Add(FileField("Location contains", path));
            advanced.Children.Add(FileField("Minimum bytes", minSize));
            advanced.Children.Add(FileField("Maximum bytes", maxSize));
            advanced.Children.Add(FileField("Created from", createdFrom));
            advanced.Children.Add(FileField("Created through", createdTo));
            advanced.Children.Add(FileField("Modified from", modifiedFrom));
            advanced.Children.Add(FileField("Modified through", modifiedTo));
            var detail = new Expander { Header = "Filters", Content = advanced };
            detail.ToolTip = "Size uses bytes. Dates use YYYY-MM-DD.";
            top.Children.Add(detail);
            Space(top, queryStatus, 5);
            AutomationProperties.SetLiveSetting(queryStatus, AutomationLiveSetting.Polite);
            DockPanel.SetDock(top, Dock.Top);
            search.Children.Add(top);

            var bottom = new StackPanel();
            var resultActions = new WrapPanel { Margin = new Thickness(0, 6, 0, 0) };
            previous = FileButton(resultActions, "Previous page", () =>
            {
                offset = Math.Max(0, offset - PageSize);
                QueueSearch(false);
            });
            next = FileButton(resultActions, "Next page", () =>
            {
                offset += PageSize;
                QueueSearch(false);
            });
            inspect = FileButton(resultActions, "Inspect metadata", () => _ = InspectResult(false));
            toShelf = FileButton(resultActions, "Add to Shelf", () => _ = InspectResult(false, true));
            toShelf.ToolTip = "Check a local file up to 64 MiB. Confirm in Shelf to read and hash it for a temporary reference.";
            ToolTipService.SetShowOnDisabled(toShelf, true);
            copyPath = FileButton(resultActions, "Copy indexed path", CopyIndexedPath);
            openDirectory = FileButton(resultActions, "Show in Explorer", () => _ = InspectResult(true));
            openDirectory.ToolTip = "Verify the selected result and open its containing folder.";
            results.PreviewKeyDown += (_, args) =>
            {
                if (args.Key != Key.Enter || !openDirectory.IsEnabled) return;
                args.Handled = true;
                _ = InspectResult(true);
            };
            bottom.Children.Add(resultActions);
            verified.MaxHeight = 75;
            verified.TextTrimming = TextTrimming.CharacterEllipsis;
            AutomationProperties.SetLiveSetting(verified, AutomationLiveSetting.Polite);
            bottom.Children.Add(verified);
            DockPanel.SetDock(bottom, Dock.Bottom);
            search.Children.Add(bottom);
            BuildResultsTable();
            search.Children.Add(results);

            foreach (var input in new[] { name, extension, path, minSize, maxSize, createdFrom, createdTo, modifiedFrom, modifiedTo })
                input.TextChanged += (_, _) => QueueSearch();
            exact.Checked += (_, _) => QueueSearch();
            exact.Unchecked += (_, _) => QueueSearch();
            kind.SelectionChanged += (_, _) => QueueSearch();
            return studio.LivingCard(search);
        }

        static Style ConfigureFileGrid(DataGrid results, string label)
        {
            results.Margin = new Thickness(0, 5, 0, 0);
            results.IsReadOnly = true;
            results.AutoGenerateColumns = false;
            results.CanUserAddRows = false;
            results.CanUserDeleteRows = false;
            results.CanUserReorderColumns = false;
            results.CanUserResizeRows = false;
            results.SelectionMode = DataGridSelectionMode.Single;
            results.SelectionUnit = DataGridSelectionUnit.FullRow;
            results.HeadersVisibility = DataGridHeadersVisibility.Column;
            results.EnableRowVirtualization = true;
            results.EnableColumnVirtualization = true;
            results.GridLinesVisibility = DataGridGridLinesVisibility.None;
            results.SetResourceReference(Control.ForegroundProperty, "Text");
            results.SetResourceReference(Control.BackgroundProperty, "LivingWell");
            results.SetResourceReference(Control.BorderBrushProperty, "LivingLine");
            results.SetResourceReference(DataGrid.RowBackgroundProperty, "LivingWell");
            results.SetResourceReference(DataGrid.AlternatingRowBackgroundProperty, "SurfaceInset");
            VirtualizingPanel.SetVirtualizationMode(results, VirtualizationMode.Recycling);
            ScrollViewer.SetCanContentScroll(results, true);
            AutomationProperties.SetName(results, label);

            var header = new Style(typeof(DataGridColumnHeader));
            header.Setters.Add(new Setter(Control.ForegroundProperty, new DynamicResourceExtension("Text")));
            header.Setters.Add(new Setter(Control.BackgroundProperty, new DynamicResourceExtension("LivingPanel")));
            header.Setters.Add(new Setter(Control.PaddingProperty, new Thickness(8, 6, 8, 6)));
            results.ColumnHeaderStyle = header;
            var textStyle = new Style(typeof(TextBlock));
            textStyle.Setters.Add(new Setter(TextBlock.MarginProperty, new Thickness(8, 3, 5, 3)));
            textStyle.Setters.Add(new Setter(TextBlock.TextTrimmingProperty, TextTrimming.CharacterEllipsis));
            var rowStyle = new Style(typeof(DataGridRow));
            var chosen = new Trigger { Property = DataGridRow.IsSelectedProperty, Value = true };
            chosen.Setters.Add(new Setter(Control.BackgroundProperty, new DynamicResourceExtension("Track")));
            chosen.Setters.Add(new Setter(Control.ForegroundProperty, new DynamicResourceExtension("Text")));
            rowStyle.Triggers.Add(chosen);
            results.RowStyle = rowStyle;
            return textStyle;
        }

        void BuildResultsTable()
        {
            var textStyle = ConfigureFileGrid(results, "Indexed file search results");
            Column("Name", "name", "name", new DataGridLength(1, DataGridLengthUnitType.Star), 110);
            Column("Location", "directory", "path", new DataGridLength(1.25, DataGridLengthUnitType.Star), 135);
            Column("Size", nameof(Entry.DisplaySize), "size", new DataGridLength(94), 70);
            Column("Type", nameof(Entry.DisplayKind), null, new DataGridLength(68), 50);
            Column("Modified", nameof(Entry.DisplayDate), "modified", new DataGridLength(150), 120);
            results.Columns[0].SortDirection = ListSortDirection.Ascending;
            results.Sorting += (_, eventArgs) =>
            {
                eventArgs.Handled = true;
                string requested = eventArgs.Column.SortMemberPath;
                if (String.IsNullOrEmpty(requested)) return;
                descending = requested == sort && !descending;
                sort = requested;
                foreach (var column in results.Columns)
                    column.SortDirection = column != eventArgs.Column ? (ListSortDirection?)null :
                        descending ? ListSortDirection.Descending : ListSortDirection.Ascending;
                QueueSearch();
            };
            results.SelectionChanged += (_, _) =>
            {
                operations.Invalidate(FileWorkspaceOperations.Kind.Inspect);
                verified.Text = "";
                UpdateControls();
            };

            void Column(string title, string property, string sorting, DataGridLength width, double minWidth)
            {
                results.Columns.Add(new DataGridTextColumn
                {
                    Header = title, Binding = new Binding(property), ElementStyle = textStyle,
                    SortMemberPath = sorting, CanUserSort = sorting != null, Width = width, MinWidth = minWidth
                });
            }
        }

        FrameworkElement BuildStorage()
        {
            var stack = new StackPanel { Margin = new Thickness(14) };
            stack.Children.Add(SectionTitle("Indexed storage", "\uEDA2"));
            Space(stack, storageStatus, 6);
            Space(stack, storageContent, 8);
            var view = new ScrollViewer();
            studio.ConfigureScroll(view, studio.LivingCard(stack));
            return view;
        }

        void RenderStorage(StorageResult summary)
        {
            storageContent.Children.Clear();
            storageContent.Children.Add(Heading($"{Size(summary.indexed_logical_bytes)} indexed logical size", 20));
            Space(storageContent, Detail($"Indexed allocated size · {Size(summary.indexed_allocated_bytes)}"), 4);
            Space(storageContent, Detail($"Volume space · {Size(summary.volume_free_bytes)} free of {Size(summary.volume_total_bytes)}"), 4);
            string growth = summary.growth_bytes.HasValue ?
                $"{(summary.growth_bytes.Value < 0 ? "\u2212" : "+")}{Size(Math.Abs(summary.growth_bytes.Value))}" : "Unavailable";
            Space(storageContent, Detail($"Logical growth since the previous snapshot · {growth}"), 4);
            Add("Largest files", (summary.largest_files ?? Array.Empty<Entry>()).Take(20)
                .Select(entry => $"{Size(entry.size_bytes)} · {entry.path}"));
            Add("Largest directories", (summary.largest_directories ?? Array.Empty<StorageDirectory>()).Take(20)
                .Select(directory => $"{Size(directory.logical_bytes)} · {directory.files:N0} files · {directory.path}"));
            Add("Extensions", (summary.types ?? Array.Empty<StorageType>()).Take(20).Select(type =>
                $"{(String.IsNullOrEmpty(type.extension) ? "No extension" : "." + type.extension)} · {type.files:N0} files · {Size(type.logical_bytes)}"));
            Add("Recently modified", (summary.recently_modified ?? Array.Empty<Entry>()).Take(20)
                .Select(entry => $"{Date(entry.modified_utc_ms)} · {entry.path}"));
            Add("Recently created", (summary.recently_created ?? Array.Empty<Entry>()).Take(20)
                .Select(entry => $"{Date(entry.created_utc_ms)} · {entry.path}"));

            void Add(string title, System.Collections.Generic.IEnumerable<string> rows)
            {
                Space(storageContent, Heading(title, 15), 14);
                var items = rows.ToArray();
                if (items.Length == 0) Space(storageContent, Detail("No entries."), 4);
                else foreach (string row in items) Space(storageContent, Detail(row), 3);
            }
        }

        FrameworkElement InformationView(string title, TextBlock detail, FrameworkElement actions = null)
        {
            var stack = new StackPanel { Margin = new Thickness(14) };
            stack.Children.Add(SectionTitle(title, "\uE9D9"));
            Space(stack, detail, 8);
            if (actions != null) Space(stack, actions, 12);
            var scroll = new ScrollViewer();
            studio.ConfigureScroll(scroll, studio.LivingCard(stack));
            return scroll;
        }

        FrameworkElement BuildStatistics()
        {
            var actions = new WrapPanel();
            remove = FileButton(actions, "Remove scope from index", () => _ = RemoveScope());
            remove.ToolTip = "Remove the selected scope and its Delta checkpoint. The source files stay in place.";
            actions.Children.Add(Detail("Removing a scope also forgets its Delta checkpoint."));
            return InformationView("File index statistics", statistics, actions);
        }

        static string IndexProgressText(long files, long folders, long skipped, long elapsed)
        {
            string rate = elapsed > 0 ? $" · {1000d * (files + (double)folders) / elapsed:N0} entries/s" : "";
            return $"{files:N0} files · {folders:N0} folders · {skipped:N0} skipped · {elapsed / 1000d:N1} s elapsed{rate}";
        }

        void PresentIndexProgress()
        {
            bool monitoring = !scanInProgress && selected != null &&
                monitorRuns.TryGetValue(selected.id, out var run) && !run.Stop.IsCancellationRequested &&
                monitorActivity.TryGetValue(selected.id, out var activity) &&
                activity.Latest?.phase is ("indexing" or "reconciling");
            bool active = scanInProgress || monitoring;
            indexProgress.IsIndeterminate = active;
            indexProgress.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
            monitorProgress.Visibility = monitoring ? Visibility.Visible : Visibility.Collapsed;
            if (monitoring)
            {
                var progress = monitorActivity[selected.id].Enumeration;
                monitorProgress.Text = progress == null ? "Updating the index…" :
                    IndexProgressText(progress.files, progress.dirs, progress.skipped, progress.elapsed_ms);
            }
        }

        void RenderScopeStats()
        {
            var scope = selected;
            scanSummary.Text = scope == null ? lastOperation :
                $"{lastOperation}\nLast saved snapshot · {Date(scope.scanned_utc_ms)}\n{scope.root}\n" +
                $"{scope.files:N0} files · {scope.dirs:N0} folders · {scope.skipped:N0} skipped";
            if (scope != null && scope.elapsed_ms > 0)
                scanSummary.Text += $"\nScan duration · {scope.elapsed_ms / 1000d:N2} s · " +
                    $"{1000d * (scope.files + scope.dirs) / scope.elapsed_ms:N0} entries/s";
            double[] samples = querySamples.OrderBy(sample => sample).ToArray();
            string latency = samples.Length < 20 ? $"{samples.Length:N0} of 20 search samples collected" :
                $"{samples[(samples.Length - 1) / 2]:N2} ms p50 · {samples[(int)Math.Ceiling(samples.Length * .95) - 1]:N2} ms p95 · {samples.Length:N0} samples";
            statistics.Text = $"Index database · {Size(indexBytes)}\n" +
                $"Scope listing · {(scopeLoadMs.HasValue ? $"{scopeLoadMs:N1} ms" : "Unavailable")}\n" +
                $"Engine search · {latency}";
            if (engineFirstPageMs.HasValue || engineCountMs.HasValue || firstPageLayoutMs.HasValue || exactCountReadyMs.HasValue)
                statistics.Text += $"\nLatest search · native page {Timing(engineFirstPageMs)} · native count {Timing(engineCountMs)}\n" +
                    $"From search input · grid ready {Timing(firstPageLayoutMs)} · exact count {Timing(exactCountReadyMs)}";
            if (scope == null) liveActivityText.Text = "";
            else statistics.Text += $"\n{RenderMonitorStats(scope)}";
            if (scope != null) statistics.Text += $"\nSnapshot generation · {scope.generation:N0}\n" +
                $"Scope coverage · {Coverage(scope)}\n{scope.files:N0} files · {scope.dirs:N0} folders · {scope.skipped:N0} skipped";

            static string Timing(double? milliseconds) => milliseconds.HasValue ? $"{milliseconds:N1} ms" : "Unavailable";
        }

        FrameworkElement BuildScopeEnrollment(out Action chooseFolder)
        {
            var root = FileInput("Folder or fixed drive path", 0, 32767);
            var error = Detail("");
            var selectedPath = Detail("");
            selectedPath.TextWrapping = TextWrapping.Wrap;
            AutomationProperties.SetLiveSetting(error, AutomationLiveSetting.Polite);
            var panel = new StackPanel { Margin = new Thickness(12) };
            var enrollment = studio.LivingCard(panel);
            var pathOptions = new StackPanel();
            var advanced = new Expander { Header = "Enter a folder or drive path", Content = pathOptions };
            var review = new StackPanel { Visibility = Visibility.Collapsed };
            review.Children.Add(selectedPath);
            var reviewButtons = new WrapPanel();
            var startScan = FileButton(reviewButtons, "Start indexing", () => Start(selectedPath.Text), true);
            FileButton(reviewButtons, "Cancel", () =>
            {
                review.Visibility = Visibility.Collapsed;
                selectedPath.Text = "";
                error.Text = "";
                add.Focus();
            });
            Space(review, reviewButtons, 6);
            panel.Children.Add(review);

            pathOptions.Children.Add(root);
            var pathButtons = new WrapPanel();
            var startPath = FileButton(pathButtons, "Index this path", () => Start(root.Text));
            Space(pathOptions, pathButtons, 6);
            panel.Children.Add(advanced);
            panel.Children.Add(error);

            chooseFolder = () =>
            {
                using var picker = new Forms.FolderBrowserDialog
                {
                    Description = "Choose a local folder to search by name.",
                    ShowNewFolderButton = false
                };
                var owner = new StudioDialogOwner(new System.Windows.Interop.WindowInteropHelper(studio).Handle);
                if (picker.ShowDialog(owner) != Forms.DialogResult.OK) return;
                selectedPath.Text = picker.SelectedPath;
                error.Text = "";
                advanced.IsExpanded = false;
                review.Visibility = Visibility.Visible;
                startScan.Focus();
            };
            root.KeyDown += (_, args) =>
            {
                if (args.Key != Key.Enter || !startPath.IsEnabled) return;
                args.Handled = true;
                Start(root.Text);
            };
            return enrollment;

            void Start(string path)
            {
                if (!enrollment.IsEnabled) return;
                string location = path.Trim().Trim('"');
                if (location.Length < 3 || location[1] != ':' || location[2] != '\\' && location[2] != '/')
                {
                    error.Text = "Choose a full local folder or drive path.";
                    return;
                }
                review.Visibility = Visibility.Collapsed;
                advanced.IsExpanded = false;
                selectedPath.Text = "";
                root.Clear();
                error.Text = "";
                _ = ScanFolder(location);
            }
        }
    }
}
