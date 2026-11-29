using System;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    int alternatePage = -1;
    Button historyButton;

    Button BuildHistoryButton()
    {
        var button = LivingButton("←", () => VisitHistory(-1));
        historyButton = button;
        AutomationProperties.SetName(button, "Navigation history");
        button.Margin = new Thickness(10, 16, 10, 0);
        button.HorizontalAlignment = HorizontalAlignment.Left;
        var tip = new ToolTip { PlacementTarget=button, Placement=PlacementMode.Right };
        tip.SetResourceReference(StyleProperty, "HistoryTip");
        button.ToolTip = tip;
        button.ToolTipOpening += (_, _) => {
            var stack = new StackPanel();
            stack.Children.Add(Heading("Navigation history", 15));
            Space(stack, Detail("Left click — Previous page"), 7);
            Space(stack, Detail("Mouse 4 / 5 — Back / Forward"), 3);
            Space(stack, Detail("Middle click — Switch between the last two pages"), 3);
            Space(stack, Detail("Right click — Open navigation history"), 3);
            if (historyIndex > 0) Space(stack, Heading("Previous: " + names[history[historyIndex-1]], 13), 8);
            if (historyIndex+1 < history.Count) Space(stack, Detail("Forward: " + names[history[historyIndex+1]]), 3);
            tip.Content = stack;
        };
        var menu = new ContextMenu { PlacementTarget=button, Placement=PlacementMode.Right };
        menu.SetResourceReference(StyleProperty, "HistoryMenu");
        button.ContextMenu = menu;
        button.ContextMenuOpening += (_, _) => {
            menu.Items.Clear();
            var seen = new HashSet<int>();
            for (int i=history.Count-1; i>=0; --i)
            {
                int cursor = i;
                int page = history[i];
                if (page==active && i!=historyIndex || !seen.Add(page)) continue;
                var item = new MenuItem { Header=names[page], IsEnabled=i!=historyIndex };
                item.SetResourceReference(StyleProperty, "HistoryItem");
                item.Click += (_, _) => NavigateToCursor(cursor);
                menu.Items.Add(item);
            }
        };
        menu.Opened += (_, _) => FadeHistory(menu);
        tip.Opened += (_, _) => FadeHistory(tip);
        return button;
    }

    void FadeHistory(FrameworkElement surface)
    {
        if (DecorativeActive)
            surface.BeginAnimation(OpacityProperty, new DoubleAnimation(.74, 1, TimeSpan.FromMilliseconds(120)) {
                FillBehavior=FillBehavior.Stop
            });
    }

    void NavigateToCursor(int index)
    {
        if (index<0 || index>=history.Count) return;
        historyIndex=index;
        SwitchPage(history[index],false);
    }

    void NavigationMouseDown(object sender, MouseButtonEventArgs e)
    {
        if(e.ChangedButton==MouseButton.XButton1 || e.ChangedButton==MouseButton.XButton2)
        {
            VisitHistory(e.ChangedButton==MouseButton.XButton1 ? -1 : 1);
            e.Handled=true;
        }
        else if(e.ChangedButton==MouseButton.Middle && alternatePage>=0)
        {
            for(var node=e.OriginalSource as DependencyObject; node!=null; node=VisualTreeHelper.GetParent(node))
            {
                if(node==historyButton) break;
                if(node is Control && !(node is ScrollViewer) && !(node is Window)) return;
                if(!(node is Visual)) return;
            }
            int target=alternatePage;
            int index=history.LastIndexOf(target, Math.Max(0,historyIndex-1));
            if(index<0 || historyIndex+1<history.Count && history[historyIndex+1]==target)
                index=history.IndexOf(target,historyIndex+1);
            if(index>=0) NavigateToCursor(index); else SelectPage(target);
            e.Handled=true;
        }
    }
}
