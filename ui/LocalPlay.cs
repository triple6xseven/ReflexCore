using System.Windows;
using System.Windows.Controls;

namespace ReflexCore.Studio;

public sealed partial class StudioWindow
{
    void BuildLocalPlay()
    {
        var page=new StackPanel{Margin=new Thickness(18,12,18,16)};
        StackPanel Group(string title,string icon,string description)
        {
            var section=StatusPanel(title,icon);
            section.Children.Add(Detail(description,13));
            Space(page,LivingCard(section),10);
            return section;
        }
        void Commands(StackPanel section,params (string Label,string Id,bool Primary)[] commands)
        {
            var row=new WrapPanel();
            foreach(var command in commands)
            {
                var button=LivingButton(command.Label,()=>Dispatch(()=>actions.GameTool(command.Id)),command.Primary);
                button.Margin=new Thickness(0,0,8,4);
                row.Children.Add(button);
            }
            Space(section,row,10);
        }
        var play=Group("Local team play","\uE7FC","Play Dust II with a teammate. Join T or CT and press H in the game to switch sides.");
        Commands(play,("Open team lobby","lobby",true),("Play offline match","match",false),("Open plant drill","practice",false));
        var vision=Group("ReflexVision","\uE890","Preview a supported local game or open the built-in test scene.");
        Commands(vision,("Show ReflexVision","vision",true),("Close ReflexVision","close-vision",false));
        var lab=Group("Shared Control","\uE7FC","Navigation, demonstrations and input diagnostics. Physical input pauses the agent. Press F12 or Ctrl+Alt+P to stop.");
        Commands(lab,("Open operator controls","lab",false));
        var history=Group("Match recordings","\uE81C","Review recorded local matches and replay files.");
        Commands(history,("Browse replays","replays",false),("Open recordings folder","recordings",false));
        ConfigureScroll(localPlay,page);
    }
}
