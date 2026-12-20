# SPDX-License-Identifier: AGPL-3.0-or-later
"""Draws the Quoin icon: lines of type locked by a wedge.

Run: python generate.py OUT_DIR. Writes four SVGs per alignment. The chosen
icon is the right-aligned version, copied here as quoin-*.svg.
"""
import json, os, sys
OUT=sys.argv[1]
INK="#17181b"; PAPER="#ffffff"; RED_L="#d6452b"; RED_D="#ec6a4c"
def edge(fill): return 'stroke="#ffffff" stroke-opacity="0.12"' if fill==INK else 'stroke="#000000" stroke-opacity="0.12"'
def tile(fill, small):
    if small: return f'<rect x="8" y="8" width="1008" height="1008" rx="226" fill="{fill}" {edge(fill)} stroke-width="16"/>'
    return f'<rect x="100" y="100" width="824" height="824" rx="185" fill="{fill}" {edge(fill)} stroke-width="6"/>'
def svg(b): return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">{b}</svg>'
def draw(bg,fg,acc,small,align):
    if small: n,lh,pitch,maxw,gap,ww,sw=3,120,200,480,44,180,24; lens={"ragged":[480,370,450],"right":[480,370,450],"justified":[480,480,290]}
    else: n,lh,pitch,maxw,gap,ww,sw=4,70,120,330,32,130,16; lens={"ragged":[330,280,330,230],"right":[330,280,330,230],"justified":[330,330,330,200]}
    H=(n-1)*pitch+lh; top=512-H/2; bot=top+H
    W=maxw+gap+ww; x0=512-W/2; right=x0+maxw
    out=""
    for i,w in enumerate(lens[align]):
        x = right-w if align=="right" else x0
        out+=f'<rect x="{x:.0f}" y="{top+i*pitch:.0f}" width="{w}" height="{lh}" rx="{lh/2}" fill="{fg}"/>'
    wx=right+gap; h=sw/2
    out+=f'<path d="M{wx+h:.0f},{top+h:.0f} L{wx+ww-h:.0f},{top+h:.0f} L{wx+h:.0f},{bot-h:.0f} Z" fill="{acc}" stroke="{acc}" stroke-width="{sw}" stroke-linejoin="round"/>'
    return tile(bg,small)+out
C=[("ragged","Ragged right","Lines set left, ragged on the right, as most people write. The wedge now runs exactly from the top of the first line to the bottom of the last, so the two halves weigh the same. Reads as text first, wedge second.","ragged"),
   ("right","Right aligned","Lines flush against the wedge, ragged on the left. Reads most like the wedge is pressing the type into place, but right-aligned text is rare in real documents, so at small sizes it can look like a mirrored icon.","right"),
   ("justified","Justified","Full lines with a short last line, the way type is actually locked up in a page. Flush to the wedge like the right-aligned version, yet still reads as ordinary text. My pick.","justified")]
data=[]; os.makedirs(f"{OUT}/svg",exist_ok=True)
for k,name,note,al in C:
    v={}
    for mode,(bg,fg,acc) in {"ink":(INK,"#f7f7f5",RED_D),"paper":(PAPER,INK,RED_L)}.items():
        for small in (False,True):
            s=svg(draw(bg,fg,acc,small,al)); key=f"{mode}{'S' if small else ''}"; v[key]=s
            open(f"{OUT}/svg/locked-{k}-{key}.svg","w").write(s)
    data.append({"key":k,"name":name,"note":note,"svg":v})
json.dump(data,open(f"{OUT}/concepts.json","w"))
