using System;
using System.Text;
using System.Xml;
using ReflexCore.SharedControl;

// Owned wire fixtures; no model, HTTP, provider process or local profile.
public static class SharedProviderEnvelopeFixture
{
    const string Model="fixture:local";
    static int checks;
    static void Check(byte[] bytes,bool terminal,bool expected)
    {
        bool accepted;
        try { accepted=SharedProvider.MatchesEnvelope(new ArraySegment<byte>(bytes),Model,terminal); }
        catch(XmlException) { accepted=false; }
        if(accepted!=expected)throw new Exception("Envelope fixture failed at " + (checks+1));
        checks++;
    }
    static void Text(string json,bool terminal,bool expected)
    {
        Check(Encoding.UTF8.GetBytes(json),terminal,expected);
    }

    public static int Run()
    {
        checks=0;
        Text(@"{""stream"":false,""model"":""fixture:local"",""images"":[""BASE64""]}".Replace("BASE64",new string('A',2200000)),false,true);
        Text(@"{""op"":{""model"":""nested""},""stream"":false,""\u006dodel"":""fixture:local""}",false,true);
        Text(@"{""model"":""other"",""stream"":false}",false,false);
        Text(@"{""model"":""fixture:local"",""Model"":""other"",""stream"":false}",false,false);
        Text(@"{""model"":""other"",""\u006dodel"":""fixture:local"",""stream"":false}",false,false);
        Text(@"{""model"":""fixture:local"",""stream"":true}",false,false);
        Text(@"{""model"":""fixture:local"",""stream"":""false""}",false,false);
        Text(@"{""model"":""fixture:local"",""stream"":false,""stream"":false}",false,false);
        Text(@"{""model"":""fixture:local""}",false,false);
        Text(@"{""model"":""fixture:local"",""done"":true,""response"":""a quoted \""model\"": \""other\""""}",true,true);
        Text(@"{""response"":{""done"":false,""model"":""foreign""},""done"":true,""model"":""fixture:local""}",true,true);
        Text(@"{""model"":""fixture:local"",""done"":false,""done"":true}",true,false);
        Text(@"{""model"":""fixture:local"",""done"":true,""\u0064one"":true}",true,false);
        Text(@"{""model"":""foreign"",""model"":""fixture:local"",""done"":true}",true,false);
        Text(@"{""model"":""fixture:local"",""Done"":true,""done"":true}",true,false);
        Text(@"{""model"":""fixture:local"",""done"":""true""}",true,false);
        Text(@"{""done"":true,""inner"":{""model"":""fixture:local""}}",true,false);
        Text(@"[{""model"":""fixture:local"",""done"":true}]",true,false);
        Text(@"{""model"":""fixture:local"",""done"":true}{}",true,false);
        Text(@"{""model"":""fixture:local"",""done"":true",true,false);
        return checks;
    }
}
