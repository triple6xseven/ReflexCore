"""Offline-only generation of the bounded, synthetic Shelf A/B fixture.

Requires Pillow and NumPy solely for regenerating; the measurement runner uses
the committed compressed bytes and expected reference, with no package installs.
"""
import base64
import hashlib
from io import BytesIO
import json
from pathlib import Path
import zlib

import numpy as np
import PIL
from PIL import Image, ImageDraw, features

W,H = 3840,2160
TW,TH = 224,126

def sha(data):
    return hashlib.sha256(data).hexdigest()

def pack(data):
    return dict(bytes=len(data), sha256=sha(data),
                zlib_base64=base64.b64encode(zlib.compress(data,9)).decode("ascii"))

def source():
    rgb = Image.new("RGB",(W,H))
    alpha = Image.new("RGBA",(W,H))
    a,b = ImageDraw.Draw(rgb),ImageDraw.Draw(alpha)
    # Large block regions, aligned to JPEG's 8x8 DCT cells, deterministic
    # nontrivial changes across output regions, including transparent edges.
    for y in range(0,H,64):
        for x in range(0,W,64):
            i,j=x//64,y//64
            r,g,bl=((31+i*17+j*11)%240+8,(53+i*13+j*23)%240+8,(91+i*7+j*19)%240+8)
            box=(x,y,min(x+63,W-1),min(y+63,H-1))
            a.rectangle(box,fill=(r,g,bl))
            b.rectangle(box,fill=(r,g,bl,(0,1,63,127,254,255)[(i+3*j)%6]))
    return rgb,alpha

def scalar_box_reference(encoded):
    with Image.open(BytesIO(encoded)) as im:
        assert im.size==(W,H)
        raw=np.asarray(im.convert("RGBA"),dtype=np.uint32)
    result=bytearray()
    for y in range(TH):
        lo,hi=y*H//TH,(y+1)*H//TH
        for x in range(TW):
            left,right=x*W//TW,(x+1)*W//TW
            cell=raw[lo:hi,left:right]
            a=cell[:,:,3]
            divisor=255*(hi-lo)*(right-left)
            # Independent per-cell calculation over independently decoded pixels.
            sums=[int(np.sum(cell[:,:,c]*a,dtype=np.uint64)) for c in (2,1,0)]
            sums.append(255*int(np.sum(a,dtype=np.uint64)))
            result.extend((v+divisor//2)//divisor for v in sums)
    return bytes(result)

def encoded(im,fmt,**opts):
    out=BytesIO()
    im.save(out,fmt,**opts)
    return out.getvalue()

def main():
    rgb,alpha=source()
    cases=[]
    for name,payload,tol in (
        ("rgb4k.jpg",encoded(rgb,"JPEG",quality=95,subsampling=0),2),
        ("alpha4k.webp",encoded(alpha,"WEBP",lossless=True,exact=True,method=4),0),
        ("alpha4k.png",encoded(alpha,"PNG",compress_level=6),0)):
        expected=scalar_box_reference(payload)
        cases.append(dict(name=name,width=W,height=H,preview_width=TW,preview_height=TH,
                          tolerance=tol,image=pack(payload),expected=pack(expected)))
    assert cases[1]["expected"]["sha256"]==cases[2]["expected"]["sha256"]
    data=dict(schema="dot-y.shelf.generated-fixtures.v1",pillow=PIL.__version__,
              numpy=np.__version__,jpeg_codec=features.version("jpg"),
              webp_codec=features.version("webp"),cases=cases)
    path=Path(__file__).with_name("fixture.json")
    path.write_text(json.dumps(data,sort_keys=True,separators=(",",":"))+"\n",encoding="utf-8")
    print("Fixture",sha(path.read_bytes()),[(c["name"],c["image"]["bytes"],c["expected"]["sha256"]) for c in cases])
if __name__=="__main__":
    main()
