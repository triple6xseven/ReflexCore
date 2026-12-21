"""Refresh the bundled Studio fonts from their pinned upstream sources."""
import argparse
from functools import partial
import concurrent.futures, hashlib, io, json, pathlib, re, urllib.request, urllib.parse, zipfile

revision="5026800714d07231937d92eb4cceabf06e05d74e"
sets={
"Modern":"Manrope,Inter,Onest,Geist,Golos Text,Geologica,IBM Plex Sans,Instrument Sans,Commissioner,Source Sans 3",
"Cyber":"Space Grotesk,Exo 2,Chakra Petch,Rajdhani,Oxanium,Orbitron,Unbounded,Michroma,Tomorrow,Saira",
"Terminal":"JetBrains Mono,IBM Plex Mono,Cascadia Code,Fira Code,Fira Mono,Iosevka,Geist Mono,Martian Mono,Space Mono,Source Code Pro,Inconsolata",
"Soft":"Outfit,Urbanist,Comfortaa,Plus Jakarta Sans,DM Sans,Rubik,Nunito,Quicksand,Jost,Bricolage Grotesque",
"Artistic":"Cormorant Garamond,Cinzel,Bodoni Moda,Playfair Display,Fraunces,Syne,Spectral,Literata,Marcellus,Instrument Serif"}
coverage={"EN":"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz", "RU":"АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ", "UK":"АБВГҐДЕЄЖЗИІЇЙКЛМНОПРСТУФХЦЧШЩЬЮЯ", "PL":"ĄĆĘŁŃÓŚŹŻ"}
def get(url):
    for attempt in range(3):
        try:
            request=urllib.request.Request(url,headers={"User-Agent":"ReflexCore-Typography"})
            with urllib.request.urlopen(request,timeout=40) as stream:
                return stream.read()
        except OSError:
            if attempt==2:raise
def api(path):
    return json.loads(get("https://api.github.com/repos/google/fonts/git/trees/"+path))


def discover_font_paths():
    top = api(revision)
    font_paths = {}
    for entry in top["tree"]:
        if entry["path"] in ("ofl", "apache", "ufl"):
            folder = entry["path"]
            for row in api(entry["sha"] + "?recursive=1")["tree"]:
                if row["type"] == "blob" and row["path"].count("/") == 1:
                    family, _ = row["path"].split("/")
                    font_paths.setdefault(family, []).append(folder + "/" + row["path"])
    return font_paths


def build(job, *, font_paths, base, font_factory, instantiate_variable_font):
    category,name=job
    key=re.sub("[^a-z0-9]","",name.lower())
    if name=="Iosevka":
        source="https://github.com/be5invis/Iosevka/releases/download/v34.9.2/PkgTTF-Iosevka-34.9.2.zip"
        notice="https://raw.githubusercontent.com/be5invis/Iosevka/v34.9.2/LICENSE.md"
        with zipfile.ZipFile(io.BytesIO(get(source))) as archive:
            leaf=next(path for path in archive.namelist() if path.lower().endswith(("/iosevka-regular.ttf","iosevka-regular.ttf")))
            original=archive.read(leaf)
        license=get(notice)
    else:
        paths=font_paths[key]
        fonts=[path for path in paths if path.endswith(".ttf") and "Italic" not in path and not re.search(r"-[A-Za-z]+\.ttf$",path) or path.endswith("-Regular.ttf")]
        assert fonts,(name,paths)
        leaf=sorted(fonts,key=lambda path:(not path.endswith("-Regular.ttf"),len(path),path))[0]
        license_path=next(path for path in paths if path.endswith(("/OFL.txt","/LICENSE.txt","/UFL.txt")))
        raw="https://raw.githubusercontent.com/google/fonts/"+revision+"/"
        source=raw+urllib.parse.quote(leaf)
        notice=raw+urllib.parse.quote(license_path)
        original=get(source)
        license=get(notice)
    assert b"SIL OPEN FONT LICENSE" in license.upper(),(name,notice,license[:200])
    font=font_factory(io.BytesIO(original),recalcTimestamp=False)
    axes={}
    if "fvar" in font:
        axes={axis.axisTag:400 if axis.axisTag=="wght" and axis.minValue<=400<=axis.maxValue else axis.defaultValue for axis in font["fvar"].axes}
        font=instantiate_variable_font(font,axes,inplace=True,updateFontNames=False)
    family=name
    if name!="Fira Mono":
        family="ReflexFace"+hashlib.sha256(key.encode()).hexdigest()[:10]
        for rec in list(font["name"].names):
            replacement={1:family,2:"Regular",3:family+" Regular",4:family+" Regular",6:family+"-Regular",16:family,17:"Regular",21:family,22:"Regular"}.get(rec.nameID)
            if replacement is not None:
                font["name"].setName(replacement,rec.nameID,rec.platformID,rec.platEncID,rec.langID)
    assert "fvar" not in font
    # WPF 4.8 can resolve the old optical-size name from STAT instead of the static family.
    if "STAT" in font:
        del font["STAT"]
    cmap=font.getBestCmap()
    languages=[lang for lang,chars in coverage.items() if all(ord(ch) in cmap for ch in chars+chars.lower())]
    out=base/(key+".ttf")
    if name=="Fira Mono":
        assert not axes and font["name"].getDebugName(1)==family
        out.write_bytes(original)
    else:
        font.save(out)
    (base/"Licenses"/(key+".txt")).write_bytes(license)
    result={"name":name,"category":category,"file":out.name,"family":family,"languages":languages,"source":source,"source_entry":leaf,"notice":notice,"license":"OFL-1.1","copyright":license.decode("utf-8-sig").splitlines()[0],"source_sha256":hashlib.sha256(original).hexdigest(),"bundled_sha256":hashlib.sha256(out.read_bytes()).hexdigest(),"static_axes":axes}
    print(name,",".join(languages),flush=True)
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--output-dir", type=pathlib.Path, default=pathlib.Path("ui/Fonts"),
        help="destination for fonts, notices and catalog (default: ui/Fonts relative to the current directory)",
    )
    args = parser.parse_args(argv)
    # This optional dependency is needed only for a refresh, not for imports or --help.
    from fontTools.ttLib import TTFont
    from fontTools.varLib.instancer import instantiateVariableFont

    font_paths = discover_font_paths()
    base = args.output_dir
    (base / "Licenses").mkdir(parents=True, exist_ok=True)
    jobs = [(category, name) for category, names in sets.items() for name in names.split(",")]
    worker = partial(
        build, font_paths=font_paths, base=base, font_factory=TTFont,
        instantiate_variable_font=instantiateVariableFont,
    )
    with concurrent.futures.ThreadPoolExecutor(max_workers=9) as pool:
        records = list(pool.map(worker, jobs))
    (base / "catalog.json").write_text(
        json.dumps(records, indent=2, ensure_ascii=False) + "\n", encoding="utf-8",
    )


if __name__ == "__main__":
    main()
