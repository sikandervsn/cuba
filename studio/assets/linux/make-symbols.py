# Makes symbols-*.ttf: only the symbols Cuba shows that its text font lacks, because Linux systems differ in the
# fonts they ship. Run it again after using a new symbol; needs fonttools and the five fonts named below
# (Noto from any Linux, the rest from the epaint_default_fonts crate) in the current folder:
#   python make-symbols.py <this folder> ../../src/*.rs ../../src/gui/*.rs
import json,sys,re,io
from fontTools.ttLib import TTFont
from fontTools import subset
out=sys.argv[1]; src=sys.argv[2:]
cps=set()
for f in src:
    t=re.sub(r'^\s*//.*$','',open(f,encoding='utf8').read(),flags=re.M)
    cps|={ord(c) for c in t if ord(c)>127 and ord(c) not in (0xfe0f,0xfeff)}
have=set(TTFont('Ubuntu-Light.ttf').getBestCmap())
todo=cps-have; print(len(cps),'symbols,',len(todo),'to add')
total=0
for n,f in enumerate(['NotoSansMath-Regular.ttf','NotoSansSymbols-Regular.ttf','NotoSansSymbols2-Regular.ttf','NotoEmoji-Regular.ttf','Hack-Regular.ttf'],1):
    font=TTFont(f); cm=font.getBestCmap()
    take={c for c in todo if c in cm}
    if n==1 and 0xff0b in todo:
        for t in font['cmap'].tables:
            if t.isUnicode() and 0x2b in t.cmap: t.cmap[0xff0b]=t.cmap[0x2b]
        take.add(0xff0b)
    if not take: continue
    o=subset.Options(); o.layout_features=[]; o.hinting=False; o.name_IDs=[0,13,14]; o.notdef_outline=False; o.glyph_names=False; o.drop_tables+=['MATH','GSUB','GPOS','GDEF']
    s=subset.Subsetter(o); s.populate(unicodes=take); s.subset(font)
    p=f'{out}/symbols-{n}.ttf'; font.save(p); import os; z=os.path.getsize(p); total+=z
    print(p.rsplit('/',1)[-1],f,z,''.join(map(chr,sorted(take)))); todo-=take
print('total',total,'left:',[hex(c) for c in todo])
