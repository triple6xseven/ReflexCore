using System;

namespace ReflexCore.Studio;

// Local OCR preprocessing for the older guest reader. Only the normalized
// copy is writable. Never move a word, carry pixels between frames, or touch
// the raw capture, army quantities, selection marks or field geometry.
internal sealed class StrategyMenuContrast
{
    internal const string Option = "REFLEX_GAME_X_MENU_CONTRAST";
    internal const string Reload = "reload";
    internal static bool ForReload => Environment.GetEnvironmentVariable(Option) == Reload;
    internal static StrategyMenuContrast ForWorker() =>
        Environment.GetEnvironmentVariable(Option) == "1" ? new StrategyMenuContrast() : null;

    enum Panel { None, Cards, Army }
    Panel last;
    int observations;
    bool finished;

    internal void Observe(byte[] frame)
    {
        if (finished) return;
        var panel = Identify(frame, out bool rankedGold);
        // A single Random request has no return to the cards after the
        // green army panel. Stop sampling before any field observations.
        if (last == Panel.Army && panel != Panel.Army) { finished = true; return; }
        if (panel != last || panel == Panel.None) observations = 0;
        last = panel;
        // Leave startup, first read and confirmation at their original
        // contrast. Only a persistent menu gets a second rendering.
        if (panel == Panel.None || ++observations <= 4) return;
        if (panel == Panel.Cards)
        {
            // The disabled Ranked surface is measured again after OCR.
            // Keep it intact even if its title needs higher contrast.
            Enhance(frame, 20, 302, 430, 49);
            Enhance(frame, 20, 351, rankedGold ? 430 : 246, 38);
        }
        else
        {
            // The action has white letters over animated lime, unlike the
            // dark tabs. Lifting its midtones merges the word into the fill.
            SeparateAttackInk(frame);
            // Give the original tab lettering a complete confirmation pair
            // with the improved action first. Each read uses one fresh frame.
            if (observations > 8)
            {
                Enhance(frame, 163, 52, 122, 40);
                Enhance(frame, 365, 48, 218, 49);
            }
        }
    }

    // Sample the original surfaces, not the type. This only selects the
    // text bands. The worker must still recognize both cards or the panel.
    static Panel Identify(byte[] frame, out bool rankedGold)
    {
        int left = 0, right = 0, neutral = 0, green = 0, red = 0;
        for (int y = 0; y < 9; ++y)
        for (int x = 0; x < 17; ++x)
        {
            int p = 4 * (960 * (354 + y * 6) + 40 + x * 10);
            if (Gold(frame, p)) ++left;
            p += 4 * 231;
            if (Gold(frame, p)) ++right;
            else if (frame[p] is >= 75 and <= 195 &&
                Math.Abs(frame[p] - frame[p+1]) < 22 && Math.Abs(frame[p] - frame[p+2]) < 22) ++neutral;
            p = 4 * (960 * (431 + y * 6) + 729 + x * 10);
            if (frame[p+1] > 152 && frame[p+1] > frame[p+2] + 14 && frame[p+1] > frame[p] + 62) ++green;
            p = 4 * (960 * (59 + (y * 30 + 4) / 8) + 865 + (x * 30 + 8) / 16);
            if (frame[p+2] > 142 && frame[p+2] > frame[p+1] + 60 && frame[p+2] > frame[p] + 60) ++red;
        }
        rankedGold = right >= 70 && right > neutral;
        bool cards = left >= 70 && right + neutral >= 70, army = green >= 40 && red >= 35;
        return cards == army ? Panel.None : cards ? Panel.Cards : Panel.Army;
    }

    static bool Gold(byte[] pixels, int p) => pixels[p+2] > 172 &&
        pixels[p+1] > pixels[p] + 32 && pixels[p+2] > pixels[p+1] + 19;

    // The guest reader compares this button across reads using a summed
    // RGB difference > 65. Keep the retry's own contribution at most 60,
    // preserve hue, and leave black outlines and white strokes unchanged.
    static void SeparateAttackInk(byte[] frame)
    {
        for (int y = 438; y < 476; ++y)
        {
            int first = 4 * (y * 960 + 766);
            for (int i = first; i < first + 4 * 120; i += 4)
            {
                int low = Math.Min(frame[i], Math.Min(frame[i+1], frame[i+2]));
                if (low <= 80) continue;
                int drop = Math.Min(20, Math.Min(low - 80, 255 - low));
                for (int c = i; c < i + 3; ++c) frame[c] -= (byte)drop;
            }
        }
    }

    // A monotone highlight stretch. Dark outlines stay dark. Saturated
    // backgrounds get no lift. Never write alpha or substitute glyphs.
    static void Enhance(byte[] frame, int x, int y, int width, int height)
    {
        for (int row = y; row < y + height; ++row)
        {
            int first = 4 * (row * 960 + x);
            for (int i = first; i < first + 4 * width; i += 4)
            {
                int low = Math.Min(frame[i], Math.Min(frame[i+1], frame[i+2]));
                if (low <= 80) continue;
                int gain = Math.Min(60, (low - 80) / 2);
                for (int c = i; c < i + 3; ++c) frame[c] = (byte)Math.Min(255, frame[c] + gain);
            }
        }
    }
}
