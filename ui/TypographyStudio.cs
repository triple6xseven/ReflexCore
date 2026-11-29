using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Media;

namespace ReflexCore.Studio;

public sealed class StudioFont
{
    public string name { get; set; }
    public string category { get; set; }
    public string family { get; set; }
    public string file { get; set; }
    public string[] languages { get; set; }
    public string Coverage => String.Join("  ·  ",languages ?? Array.Empty<string>());
}

public sealed partial class StudioWindow
{
    const string TypePreferences="studio-typography.json";
    static readonly string[] FontRoles={"Interface","Heading","Navigation","Button","Technical","Log","Metric"};
    static readonly string[] PresetNames={"Emerald Glass","Neural Studio","Cyber Engine","Signature","Soft Pastel","Industrial"};
    static readonly string[][] PresetFonts={
        new[]{"Manrope","Manrope","Manrope","Manrope","JetBrains Mono","JetBrains Mono","JetBrains Mono"},
        new[]{"Inter","Space Grotesk","Inter","Inter","IBM Plex Mono","IBM Plex Mono","IBM Plex Mono"},
        new[]{"Exo 2","Rajdhani","Exo 2","Exo 2","Cascadia Code","Cascadia Code","Cascadia Code"},
        new[]{"Onest","Cormorant Garamond","Onest","Onest","IBM Plex Mono","IBM Plex Mono","IBM Plex Mono"},
        new[]{"Outfit","Comfortaa","Outfit","Outfit","JetBrains Mono","JetBrains Mono","JetBrains Mono"},
        new[]{"IBM Plex Sans","IBM Plex Sans","IBM Plex Sans","IBM Plex Sans","IBM Plex Mono","IBM Plex Mono","IBM Plex Mono"}
    };
    static readonly string FontDirectory=Path.Combine(Path.GetDirectoryName(typeof(StudioWindow).Assembly.Location),"Fonts");
    static readonly Uri FontRoot=new(FontDirectory+Path.DirectorySeparatorChar,UriKind.Absolute);
    readonly Dictionary<string,FontFamily> typeFamilies=new();
    Dictionary<string,object> typeSettings;
    StudioFont[] fontCatalogue;
    double typeSize=14;
    int typeWeight=400;
    StackPanel typographySection;

    StudioFont[] FontCatalogue()
    {
        if(fontCatalogue!=null)return fontCatalogue;
        using var reader=new StreamReader(Path.Combine(FontDirectory,"catalog.json"),Encoding.UTF8);
        return fontCatalogue=new JavaScriptSerializer { MaxJsonLength=131072 }.Deserialize<StudioFont[]>(reader.ReadToEnd());
    }

    FontFamily TypefaceFor(string name)
    {
        if(typeFamilies.TryGetValue(name,out var cached))return cached;
        var font=FontCatalogue().FirstOrDefault(item=>item.name==name);
        if(font==null)return new FontFamily("Segoe UI");
        // WPF uses the next family only for characters unavailable in the first one.
        var family = new FontFamily(FontRoot,"./"+font.file+"#"+font.family+", Segoe UI, Arial");
        typeFamilies.Add(name,family);
        return family;
    }

    void ApplyTypography()
    {
        typeSettings ??= WidgetSettings.Read(Path.Combine(WidgetSettings.Folder,TypePreferences));
        typeSize=Math.Max(12,Math.Min(18,WidgetSettings.Number(typeSettings,"size",14)));
        typeWeight=WidgetSettings.Number(typeSettings,"weight",400)>=600?600:400;
        string preset=WidgetSettings.String(typeSettings,"preset");
        int selected=Array.IndexOf(PresetNames,preset);
        if(selected<0)
        {
            selected=current.Name switch {
                "Emerald Current"=>0,"Graphite Pulse"=>1,"Hacker"=>2,_=>current.Dark?5:4
            };
        }
        for(int i=0;i<FontRoles.Length;i++)
        {
            var key=FontRoles[i];
            var name=WidgetSettings.String(typeSettings,"font_"+key);
            Resources["Type"+key]=TypefaceFor(name.Length>0?name:PresetFonts[selected][i]);
        }
        SetResourceReference(FontFamilyProperty,"TypeInterface");
        FontSize=typeSize;
        FontWeight=FontWeight.FromOpenTypeWeight(typeWeight);
        Resources["TypeSize"]=typeSize;
    }

    void VerifyTypography()
    {
        var fonts=FontCatalogue();
        if(fonts.Length!=50||fonts.Select(font=>font.name).Distinct().Count()!=50)
            throw new InvalidOperationException("Curated font count is invalid");
        foreach(var font in fonts)
        {
            var family=new FontFamily(FontRoot,"./"+font.file+"#"+font.family);
            if(!new Typeface(family,FontStyles.Normal,FontWeights.Normal,FontStretches.Normal).TryGetGlyphTypeface(out var glyphs) ||
                !glyphs.FamilyNames.Values.Contains(font.family))
                throw new InvalidOperationException("Bundled font did not load: "+font.name+
                    " expected "+font.family+" actual "+(glyphs==null?"none":String.Join(", ",glyphs.FamilyNames.Values)));
            foreach(var pair in new[]{("EN","Az"),("RU","ЁёЙй"),("UK","ҐґЄєІіЇї"),("PL","ĄąĆćĘęŁłŃńÓóŚśŹźŻż")})
                if(font.languages.Contains(pair.Item1) && !pair.Item2.All(c=>glyphs.CharacterToGlyphMap.ContainsKey(c)))
                    throw new InvalidOperationException("Bundled font coverage differs from its catalogue: "+font.name);
        }
    }

    void TypographySettings(StackPanel page)
    {
        var panel=StatusPanel("Typography Studio","\uE8D2");
        panel.Children.Add(Detail("Choose a role, then select a font. Missing characters use the Windows language fallback.",12));
        var pickers=new WrapPanel();
        var role=new ComboBox{ItemsSource=FontRoles,SelectedIndex=0,MinWidth=130,Margin=new Thickness(0,0,8,6)};
        AutomationProperties.SetName(role,"Typography role");
        var group=new ComboBox{ItemsSource=new[]{"All","Modern","Cyber","Terminal","Soft","Artistic","Favorites"},SelectedIndex=0,MinWidth=128};
        AutomationProperties.SetName(group,"Font category");
        pickers.Children.Add(role);
        pickers.Children.Add(group);
        var applyAll=new System.Windows.Controls.Primitives.ToggleButton
        {
            Content="Apply to all roles",
            IsChecked=WidgetSettings.Bool(typeSettings,"apply_all",true),
            Padding=new Thickness(10,6,10,6),
            Margin=new Thickness(8,0,0,6)
        };
        applyAll.SetResourceReference(StyleProperty,"LivingToggle");
        role.IsEnabled=applyAll.IsChecked!=true;
        pickers.Children.Add(applyAll);
        Space(panel,pickers,9);

        TextBox Field(string label)
        {
            var box=new TextBox{MaxLength=106};
            AutomationProperties.SetName(box,label);
            box.SetResourceReference(StyleProperty,"LivingInput");
            return box;
        }
        var search=Field("Search font families");
        var sample=Field("Preview text");
        sample.Text="ReflexCore · Съёмка · Ґанок, їжак, єдність · Zażółć gęślą jaźń · 012345";
        Space(panel,Label("Search font families",12),8);
        Space(panel,search,4);
        Space(panel,Label("Preview text",12),8);
        Space(panel,sample,4);
        var feedback=Detail("",12);
        var previewHeading=Heading("Interface specimen",19);
        var previewBody=Detail("Verify a Handoff Folder",13);
        previewBody.SetResourceReference(TextBlock.FontSizeProperty,"TypeSize");

        var previewMetrics=Label("12.8 ms  ·  138 MiB",13);
        previewMetrics.SetResourceReference(TextBlock.FontFamilyProperty,"TypeMetric");
        var preview=new StackPanel{Margin=new Thickness(12)};
        preview.Children.Add(previewHeading);
        Space(preview,previewBody,5);
        var previewNavigation=Label("Overview     Agent     History",12);
        previewNavigation.SetResourceReference(TextBlock.FontFamilyProperty,"TypeNavigation");
        Space(preview,previewNavigation,8);
        var previewAction=Label("Approve selected",13,"Accent");
        previewAction.SetResourceReference(TextBlock.FontFamilyProperty,"TypeButton");
        Space(preview,previewAction,8);
        var previewTechnical=Label("artifact.verify_saved_text",12);
        previewTechnical.SetResourceReference(TextBlock.FontFamilyProperty,"TypeTechnical");
        Space(preview,previewTechnical,8);
        var previewLog=Detail("Verification recorded",12);
        previewLog.SetResourceReference(TextBlock.FontFamilyProperty,"TypeLog");
        Space(preview,previewLog,4);
        Space(preview,previewMetrics,5);
        var live=LivingCard(preview);


        var gallery=new ListBox{Height=330};
        gallery.Resources[typeof(System.Windows.Controls.Primitives.ScrollBar)]=Resources["LivingScroll"];
        gallery.SetResourceReference(StyleProperty,"LivingQueueList");
        AutomationProperties.SetName(gallery,"Curated fonts");
        var face=new FrameworkElementFactory(typeof(FontSpecimen));
        face.SetBinding(DataContextProperty,new Binding());
        gallery.ItemTemplate=new DataTemplate{VisualTree=face};
        FontSpecimen.SetOwner(gallery,this);
        FontSpecimen.SetSample(gallery,sample.Text);
        var grid=SplitWorkspace(gallery,live,260);


        void Save()
        {
            try{WidgetSettings.Save(typeSettings,typeSettings.Keys.ToArray(),TypePreferences);}
            catch(IOException){feedback.Text="Typography could not be saved.";}
            catch(UnauthorizedAccessException){feedback.Text="Typography settings are unavailable.";}
        }
        applyAll.Click+=(_,_)=>{
            bool all=applyAll.IsChecked==true;
            role.IsEnabled=!all;
            typeSettings["apply_all"]=all;
            feedback.Text=all?"The next selection applies to every role.":"The next selection applies to the selected role.";
            Save();
        };
        bool changing=false;
        var favorites=new HashSet<string>(WidgetSettings.String(typeSettings,"favorites").Split('|'));
        void Refresh()
        {
            changing=true;
            var selection=gallery.SelectedItem;
            string filter=group.SelectedItem as string;
            gallery.ItemsSource=FontCatalogue().Where(font=>font.name.IndexOf(search.Text.Trim(),StringComparison.OrdinalIgnoreCase)>=0 &&
                (filter=="All"||filter==font.category||filter=="Favorites"&&favorites.Contains(font.name))).ToArray();
            gallery.SelectedItem=selection;
            changing=false;
        }
        search.TextChanged+=(_,_)=>Refresh();
        group.SelectionChanged+=(_,_)=>Refresh();
        sample.TextChanged+=(_,_)=>FontSpecimen.SetSample(gallery,sample.Text);
        gallery.SelectionChanged+=(_,_)=>{
            if(changing||!(gallery.SelectedItem is StudioFont font))return;
            bool all=applyAll.IsChecked==true;
            foreach(string target in all?FontRoles:new[]{(string)role.SelectedItem})
                typeSettings["font_"+target]=font.name;
            ApplyTypography();
            feedback.Text=(all?"All roles":(string)role.SelectedItem)+" · "+font.name+" · native coverage "+font.Coverage;
            Save();
        };
        var commands=new WrapPanel();
        void Button(string title,Action action)
        {
            var button=LivingButton(title,action);
            button.Margin=new Thickness(0,0,7,6);
            commands.Children.Add(button);
        }
        Button("Toggle favorite",()=>{
            if(!(gallery.SelectedItem is StudioFont font))return;
            bool added=favorites.Add(font.name);
            if(!added)favorites.Remove(font.name);
            typeSettings["favorites"]=String.Join("|",favorites.OrderBy(item=>item));
            feedback.Text=font.name+(added?" added to favorites.":" removed from favorites.");
            Save();Refresh();
        });
        void SelectPreset(string preset)
        {
            typeSettings["preset"]=preset;
            foreach(var name in FontRoles)typeSettings["font_"+name]="";
            ApplyTypography();Save();
        }
        Button("Reset to theme defaults",()=>{
            typeSettings["size"]=14;
            typeSettings["weight"]=400;
            SelectPreset("");
            feedback.Text="Theme typography restored.";
        });
        Button("Save my preset",()=>{
            foreach(var name in FontRoles)
                typeSettings["saved_"+name]=WidgetSettings.String(typeSettings,"font_"+name);
            typeSettings["saved_preset"]=WidgetSettings.String(typeSettings,"preset");
            typeSettings["saved_size"]=typeSize;
            typeSettings["saved_weight"]=typeWeight;
            Save();feedback.Text="Personal preset saved.";
        });
        Button("Load my preset",()=>{
            if(!typeSettings.ContainsKey("saved_size")){feedback.Text="No personal preset saved.";return;}
            foreach(string key in FontRoles.Select(item=>"font_"+item).Concat(new[]{"preset","size","weight"}))
                if(typeSettings.TryGetValue("saved_"+key.Replace("font_",""),out var value))typeSettings[key]=value;
            ApplyTypography();Save();
            feedback.Text="Personal preset loaded.";
        });
        Space(panel,commands,8);

        var options=new WrapPanel();
        var presets=new ComboBox{ItemsSource=PresetNames,MinWidth=162,Margin=new Thickness(0,0,8,6)};
        AutomationProperties.SetName(presets,"Typography preset");
        presets.SelectionChanged+=(_,_)=>{if(presets.SelectedItem is string value)SelectPreset(value);};
        options.Children.Add(presets);
        var size=new ComboBox{ItemsSource=new[]{12,13,14,15,16,17,18},SelectedItem=(int)typeSize,MinWidth=60,Margin=new Thickness(0,0,8,6)};
        AutomationProperties.SetName(size,"Body font size");
        size.SelectionChanged+=(_,_)=>{if(size.SelectedItem is int value){typeSettings["size"]=value;ApplyTypography();Save();}};
        options.Children.Add(size);
        var weight=new ComboBox{ItemsSource=new[]{"Regular","Semibold"},SelectedIndex=typeWeight==400?0:1,MinWidth=112};
        AutomationProperties.SetName(weight,"Body font weight");
        weight.SelectionChanged+=(_,_)=>{typeSettings["weight"]=weight.SelectedIndex==1?600:400;ApplyTypography();Save();};
        options.Children.Add(weight);
        Space(panel,Label("Preset, size and weight",12),8);
        Space(panel,options,5);
        Space(panel,feedback,5);
        Space(panel,grid,10);
        page.Children.Add(LivingCard(panel));
        Refresh();
    }

    public sealed class FontSpecimen : StackPanel
    {
        static readonly DependencyProperty OwnerProperty=DependencyProperty.RegisterAttached("Owner",typeof(StudioWindow),typeof(FontSpecimen),
            new FrameworkPropertyMetadata(null,FrameworkPropertyMetadataOptions.Inherits,Change));
        static readonly DependencyProperty SampleProperty=DependencyProperty.RegisterAttached("Sample",typeof(string),typeof(FontSpecimen),
            new FrameworkPropertyMetadata("",FrameworkPropertyMetadataOptions.Inherits,Change));
        internal static void SetOwner(DependencyObject target,StudioWindow owner)=>target.SetValue(OwnerProperty,owner);
        internal static void SetSample(DependencyObject target,string value)=>target.SetValue(SampleProperty,value);
        readonly TextBlock label=Label("",12), sample=Label("",18);
        public FontSpecimen()
        {
            Children.Add(label);
            Children.Add(sample);
            sample.TextTrimming=TextTrimming.CharacterEllipsis;
            DataContextChanged+=(_,_)=>Refresh();
        }
        static void Change(DependencyObject element,DependencyPropertyChangedEventArgs e)
        {
            if(element is FontSpecimen card)card.Refresh();
        }
        void Refresh()
        {
            if(!(DataContext is StudioFont font)||!(GetValue(OwnerProperty) is StudioWindow window))return;
            label.Text=font.name+"   ·   "+font.category+"   ·   "+font.Coverage;
            sample.FontFamily=window.TypefaceFor(font.name);
            sample.Text=(string)GetValue(SampleProperty);
        }
    }
}