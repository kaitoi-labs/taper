"""Offline replay compositor. All positions, cuts and transitions use a fixed frame clock."""
from collections import Counter, deque
from concurrent.futures import ThreadPoolExecutor
from threading import get_ident
from difflib import SequenceMatcher
from replay_voice import sidecars
from functools import lru_cache
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import textwrap

from PIL import Image, ImageDraw, ImageFont, ImageOps, ImageFilter

FPS = 24
INK, PAPER, ORANGE = "#161719", "#f6f5ee", "#ff571d"
MUTED, MINT, BLUE = "#afb9b8", "#a1e3ce", "#dbebec"


def ease(t):
    t = min(1, max(0, t))
    return t*t*(3-2*t)


def font(size, kind="regular"):
    # A FreeType face has mutable layout state. Never share one between workers.
    return _font(size, kind, get_ident())


@lru_cache(maxsize=240)
def _font(size, kind, thread):
    mono = kind == "mono"
    bold = kind == "bold"
    names = ["Menlo.ttc", "DejaVuSansMono.ttf", "consola.ttf", "LiberationMono-Regular.ttf"] if mono else [
        "HelveticaNeue.ttc", "DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf",
        "arialbd.ttf" if bold else "arial.ttf", "LiberationSans-"+("Bold" if bold else "Regular")+".ttf"]
    for name in names:
        try:
            return ImageFont.truetype(name, size, index=int(bold and name.endswith(".ttc")))
        except OSError:
            pass
    return ImageFont.load_default(size)


def text(im, x, y, words, size, color, kind="regular", anchor="lm", width=None):
    d = ImageDraw.Draw(im)
    words = " ".join(str(words).splitlines())
    f = font(size, kind)
    if width and f.getlength(words) > width:
        size = max(18, int(size*width/f.getlength(words)))
        f = font(size, kind)
        while len(words) > 2 and f.getlength(words) > width:
            words = words[:-2]+"…"
    d.text((x, y), words, font=f, anchor=anchor, fill=color)


def logo(im, x, y, brand, color=PAPER, h=64):
    mark = Image.new("RGBA", (190, 217))
    for face in [[(3,53),(95,0),(186,52),(95,66),(58,88),(58,113)],
                 [(0,58),(58,130),(95,152),(117,139),(93,216),(0,164)],
                 [(110,75),(189,57),(189,164),(98,216),(132,130),(132,88)]]:
        ImageDraw.Draw(mark).polygon(face, ORANGE)
    mark.thumbnail((h, h), Image.Resampling.LANCZOS)
    im.paste(mark, (x, y-h//2), mark)
    text(im, x+h+4, y-2, brand, int(h*0.93), color, "bold", width=310)


def title(im, label, right="", color=INK, secondary="#555957"):
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((54, 57, 62, 97), 4, ORANGE)
    text(im, 80, 76, label, 40, color, "bold", width=im.width-380)
    text(im, im.width-52, 76, right, 27, secondary, "mono", "rm", 265)


@lru_cache(maxsize=8)
def picture(path):
    with Image.open(path) as src:
        return ImageOps.exif_transpose(src).convert("RGBA")


def fit(im, path, rect, trim=False, extend=False):
    x, y, w, h = rect
    art = picture(path)
    if trim:
        art = art.crop(art.getbbox())
    art = ImageOps.contain(art, (int(w), int(h)), Image.Resampling.LANCZOS)
    left, top = round(x+(w-art.width)/2), round(y+(h-art.height)/2)
    if extend and top>0 and left<=0:
        # Carry a wide studio backdrop into portrait without cropping the object.
        for edge, y0, y1 in ((0,0,top),(art.height-1,top+art.height,im.height)):
            row = art.crop((0,edge,art.width,edge+1))
            if y1>y0 and all(hi-lo<=60 for lo,hi in row.getextrema()) and row.getextrema()[3][0]==255:
                strip = row.resize((32,1)).resize((art.width,y1-y0))
                im.paste(strip,(left,y0))
    im.paste(art,(left,top),art)


def paragraph(im, message, box, size, color):
    x,y,w,h = box
    for pts in range(size, 22, -2):
        f = font(pts, "bold")
        lines = []
        for word in message.split():
            if not lines or f.getlength(lines[-1]+" "+word) > w:
                lines.append(word)
            else:
                lines[-1] += " "+word
        if len(lines)*pts*1.12 <= h:
            break
    step = int(pts*1.12)
    for i,line in enumerate(lines[:max(1,h//step)]):
        text(im, x, y+step*i, line, pts, color, "bold", "lt", w)
    return y + len(lines)*step



def changed(before, after):
    old, new = before.splitlines(), after.splitlines()
    for op,i,j,x,y in SequenceMatcher(None,old,new,autojunk=False).get_opcodes():
        if op != "equal":
            yield list(enumerate(old[i:j],i+1)), list(enumerate(new[x:y],x+1))


def excerpt(before, after, cols, selected=None, edit=None):
    # Group snippets around the declaration and the operation that changed.
    # A gap in the real source is always marked, including very long literals.
    if selected:
        source = after.splitlines()
        pairs = [(n,source[n-1]) for n in selected]
    else:
        pairs = [pair for diff in changed(before,after) for pair in diff[0 if edit=="old" else 1]
                 if pair[1].strip() and not pair[1].lstrip().startswith("//")]
        if not edit:
            heads = [p for p in pairs if re.match(r"^(design|param|component|part|group|instances|label|finish|profile)\s",p[1])]
            pairs = (heads or pairs)[:3] if not before else (heads or pairs)[-2:]
    rows = []
    prev = 0
    for n,line in pairs[:4 if edit else 8]:
        line = line.expandtabs(2).rstrip()
        if not line.strip():
            continue
        if rows and n != prev+1:
            rows.append((0,"…"))
        prev = n
        if edit and len(pairs)==1:
            source = (before if edit=="old" else after).splitlines()
            for number in range(max(1,n-2),n):
                context = source[number-1].rstrip()
                rows.append((-number,context if len(context)<=cols else context[:cols-2].rsplit(" ",1)[0]+" …"))
        if edit:
            # Show the changed token even for very long sweep profiles.
            other = (before if edit=="new" else after).splitlines()
            pivot = len(os.path.commonprefix([line,other[n-1]])) if n<=len(other) else 0
            if pivot > cols-6:
                # Preserve the field name and start the next row at a token.
                op = line.rfind("|>",0,pivot+1)
                if op<0 or pivot-op>cols-8:
                    op = max(line.rfind(c,0,pivot-cols//3)+1 for c in (" ",",","("))
                    op = max(op,pivot-cols+12)
                if "=" in line[:op]:
                    rows.append((n,line[:line.index("=")+1][:cols-3]+" …"))
                    n = 0
                line = "… "+line[op:].lstrip()
        if len(line)>cols*(2 if edit else 1.5):
            cut = max(line.rfind(c,0,cols-2) for c in (" ",",","("))
            line = line[:cut+1 if cut>cols//2 else cols-2].rstrip()+" …"
        for i,chunk in enumerate(textwrap.wrap(line,width=cols,subsequent_indent="  ",break_on_hyphens=False)):
            rows.append((n if i==0 else 0,chunk))
    return rows or [(0,"…")]


TOKENS = re.compile(
    r'//.*|#[0-9A-Fa-f]{6,8}|"(?:\\.|[^"\\])*"|(?<=\))kg\*m2\b|[A-Za-z_]\w*|'
    r'-?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?'
    r'(?:ms|mm|um|nm|cm|deg|rad|in|m|kg/m3|kg|N\*s/m|N\*m\*s/rad|N/m|N\*m/rad|N\*m|N)?|\|>|\s+|.'
)
KEYWORDS = set(
    "design language param length angle count part body color material solid profile group "
    "let for in if else repeat rotate translate pivot place finish surface path scale "
    "component instances label row fit at members layout assert override cast "
    "by to boxes colliders clearance between touch offset pads approach probe size".split()
)
DECLARATIONS = set(
    "mechanism hinge slide axis bearing site pose coverage base moving mass density "
    "center inertia friction damping grasp test_stop obstacle sweep allow_contact loose motor sequence".split()
)


def code_line(im, n, line, y, pts, count=None):
    face = font(pts, "mono")
    d = ImageDraw.Draw(im)
    if n:
        text(im,91,y,str(n),pts-5,"#939b9e","mono","rm")
    x = 119
    first = True
    for token in TOKENS.findall(line[:count]):
        keyword = token in KEYWORDS or (first and token in DECLARATIONS)
        first = first and token.isspace()
        color = "#ff9860" if keyword else "#ffd589" if token.startswith(("#",'"')) else (
            "#c7b4ff" if token == "kg*m2" or re.match(r"-?\.?\d", token) else MINT if token[0].isalpha() else PAPER)
        d.text((x,y), token, font=face, fill=color, anchor="lm")
        x += face.getlength(token)
    if count is not None:
        d.rectangle((x+3,y-pts//2,x+7,y+pts//2),ORANGE)


@lru_cache(maxsize=8)
def background(size):
    glow = Image.radial_gradient("L").resize(size)
    return ImageOps.colorize(glow,"#fcfbf6","#e1dfda")


def cursor(im,x,y,click=0):
    d = ImageDraw.Draw(im)
    if 0 < click < 1:
        r = int(15+42*click)
        d.ellipse((x-r,y-r,x+r,y+r),outline=ORANGE,width=max(1,int(6-6*click)))
    p = [(x+dx,y+dy) for dx,dy in ((0,0),(4,40),(14,30),(24,50),(32,46),(22,26),(37,25))]
    d.polygon(p,INK)
    d.line(p+[p[0]],PAPER,width=3,joint="curve")


def wipe(old,new,t):
    if t<=0:
        return old
    if t>=1:
        return new
    x = int(old.width*ease(t))
    im = old.copy()
    im.paste(new.crop((0,0,x,im.height)))
    ImageDraw.Draw(im).rectangle((x-3,0,x+3,im.height),ORANGE)
    return im


def subtitles(path):
    if not path:
        return []
    def timing(stamp):
        h,m,s = stamp.replace(",",".").split(":")
        return round((int(h)*3600 + int(m)*60 + float(s))*FPS)
    blocks = []
    for block in re.split(r"\n\s*\n",path.read_text(encoding="utf-8-sig").strip()):
        _, cue, *lines = block.splitlines()
        start, end = cue.split(" --> ")
        blocks.append((timing(start),timing(end)," ".join(lines)))
    return blocks


class Film:
    def __init__(self, a, engine, stages, final, recorded, work):
        self.cues = subtitles(a.captions)
        self.a, self.engine, self.stages, self.final, self.work = a, engine, stages, final, work
        self.recorded = recorded
        self.high = a.quality == "high"
        self.size = {"landscape": (1920,1080), "vertical": (1080,1920), "square": (1080,1080)}[a.format]
        self.w,self.h = self.size
        self.stacked = self.w <= self.h
        self.view_size = self.size
        self.box = (self.w, round(self.h*.48)) if self.stacked else (888,self.h)
        self.right = (self.w, self.h-self.box[1]) if self.stacked else (self.w-self.box[0],self.h)
        self.total = a.duration*FPS
        self.prior = self.tick(10)-self.tick(8.5) if a.before else 0
        self.turn_start = 17.625 if a.joint else 19 if a.before else 13
        self.frames = self.tick(21+14/24 if a.before else 18)-self.tick(self.turn_start)
        self.filename = re.sub(r"[^\w-]", "-",a.title).strip("-").lower()+"."+engine
        self.story = a.story
        if self.cues and any(not 0<=start<stop<=self.total for start,stop,_ in self.cues):
            raise ValueError("Time captions within the video duration")
        self.pts = 36 if self.h>1080 else 27 if self.stacked else 30
        self.step = round(self.pts*1.55)
        self.columns = int((self.box[0]-165)/font(self.pts,"mono").getlength("0"))
        self.typed = []
        self.ends = []
        last = ""
        for i,item in enumerate(stages):
            selection = self.story.get("lines")
            lines = excerpt(last,item["text"],self.columns,selection[i] if selection else None)
            self.typed.extend(lines)
            self.ends.append(len(self.typed))
            last = item["text"]
        self.diffs = [excerpt(last,final["text"],self.columns,edit=k) for k in ("old","new")] if a.edit else []

    def tick(self,t):
        return round(self.total*t/27)

    def split(self,left,right):
        im = Image.new("RGB", self.size)
        if self.stacked:
            im.paste(right)
            im.paste(left,(0,right.height))
            ImageDraw.Draw(im).rectangle((0,right.height,self.w,right.height+4),ORANGE)
        else:
            im.paste(left)
            im.paste(right,(left.width,0))
            ImageDraw.Draw(im).rectangle((left.width,0,left.width+4,self.h),ORANGE)
        return im

    def stage_path(self,i):
        if not self.high:
            return self.stages[i]["view"]
        if i+1 < len(self.stages):
            return self.work/f"stage-{i:04}.png"
        return self.work/("prior-0000.png" if self.prior else "turn-0000.png")

    def turn_path(self,t,prior=False):
        if not self.high:
            return (self.stages[-1] if prior else self.final)["view"]
        prefix,count = ("prior",self.prior) if prior else ("turn",self.frames)
        return self.work/f"{prefix}-{round(t*(count-1)):04}.png"

    @lru_cache(maxsize=6)
    def subject(self,path):
        art = picture(path)
        if art.getextrema()[3][0]==0:
            return art, art.getbbox()
        # Trim only connected-looking uniform margins on opaque preview images.
        from PIL import ImageChops
        flat = Image.new("RGB",art.size,art.getpixel((0,0))[:3])
        delta = ImageChops.difference(art.convert("RGB"),flat).convert("L")
        bounds = delta.point(lambda v: 255 if v>7 else 0).getbbox()
        return art,bounds or (0,0,*art.size)

    def model(self,im,path,rect,lock=None):
        x,y,w,h = rect
        art,box = self.subject(path)
        if lock:
            box = lock
        x0,y0,x1,y1 = box
        s = min(w/(x1-x0),h/(y1-y0))
        dx,dy = round(x+(w-(x1-x0)*s)/2),round(y+(h-(y1-y0)*s)/2)
        size = max(1,round((x1-x0)*s)),max(1,round((y1-y0)*s))
        img = art.crop(box).resize(size,Image.Resampling.LANCZOS)
        if self.high:
            # The shadow stays with the base as a split panel expands.
            bottom = (img.getbbox() or (0,0,*size))[3]
            shade = Image.new("L",(260,55))
            ImageDraw.Draw(shade).ellipse((36,20,224,34),fill=105)
            shade = shade.filter(ImageFilter.GaussianBlur(8)).resize((size[0],min(196,size[0]//5+44)))
            sy = dy+bottom-shade.height//2
            im.paste("#302c2a",(dx,sy,dx+shade.width,sy+shade.height),shade)
        else:
            im.paste(art.getpixel((0,0))[:3], (0,0,*im.size))
        im.paste(img,(dx,dy),img)
        return dx,dy,*size

    def panel_rect(self,size=None):
        w,h = size or self.right
        return (.044*w,.14*h,w*.912,h*.68)

    @lru_cache(maxsize=1)
    def reference(self):
        a = self.a
        im = background(self.right).copy()
        w,h = self.right
        if a.photo:
            fit(im,a.photo,(42,int(h*.14),w-84,int(h*.67)),True)
        else:
            self.model(im,self.stage_path(len(self.stages)-1),self.panel_rect())
        title(im,"Reference photo" if a.photo else "Original design")
        text(im,w//2,h*.88,a.credit or "",min(29,h//21),"#565653","mono","mm",w-92)
        return im

    def intro(self,t=1):
        a = self.a
        left = Image.new("RGB",self.box,INK)
        w,h = self.box
        small = h<620
        if not a.no_brand:
            logo(left,55,60 if small else 88,self.engine,h=49 if small else 74)
        else:
            title(left,"Design brief",color=PAPER)
        prompt = a.prompt or ("Model this " if a.photo else "Build this ")+a.title[:1].lower()+a.title[1:]+"."
        base = paragraph(left,prompt,(53,round(h*.245),w-104,round(h*.24)),min(104,h//10),PAPER)
        sub = self.story.get("request","Keep it editable.")
        pts = int(min(h*.084,80)*(w-104)/max(w-104,font(min(round(h*.084),80),"bold").getlength(sub)))
        typed = sub[:round(min(1,t*1.65)*len(sub))]
        y = base+int(pts*.6)
        text(left,53,y,typed,pts,"#ff8658","bold",width=w-116)
        d = ImageDraw.Draw(left)
        if t<.78:
            cx = 59+font(pts,"bold").getlength(typed)
            d.line((cx,y-pts*.5,cx,y+pts*.5),ORANGE,5)
        y = int(h*.715)
        x = w-112
        d.line((55,y-h*.08,w-64,y-h*.08),"#474749",2)
        text(left,55,y,"Ask your agent",30 if small else 38,MUTED)
        radius = (33 if small else 47)-int(5*ease((t-.82)*20))
        d.ellipse((x-radius,y-radius,x+radius,y+radius),ORANGE)
        d.line((x,y-17,x,y+17),PAPER,5)
        d.line((x-16,y,x,y-17,x+16,y),PAPER,5)
        if t>.55:
            q = 1-ease((t-.55)/.30)
            cursor(left,x+88*q,y+98*q,(t-.85)/.16)
        return self.split(left,self.reference())

    @lru_cache(maxsize=1)
    def framing(self):
        # Start close to a small subassembly, then pull back once, before
        # the next parts appear. Never fit each checkpoint independently.
        if not self.high or self.recorded:
            return None
        boxes = [self.subject(self.stage_path(j))[1] for j in range(len(self.stages))]
        w,h = self.panel_rect()[2:]
        def scale(b):
            return max((b[2]-b[0])/w,(b[3]-b[1])/h)
        last = next(i for i,b in enumerate(boxes) if scale(b)>=scale(boxes[-1])*.69)
        return last,boxes[max(0,last-1)],boxes[-1]

    @lru_cache(maxsize=8)
    def stage(self,i,lock):
        im = background(self.right).copy()
        self.model(im,self.stage_path(i),self.panel_rect(),lock)
        return im

    def badge(self,im,i):
        item = self.stages[i]
        w,h = im.size
        label = item.get("label")
        if not label:
            previous = self.stages[i-1]["positions"] if i else {}
            groups = Counter(key.partition(".")[0] for key in item["positions"] if key not in previous)
            name = groups.most_common(1)[0][0] if groups else ""
            label = re.sub(r"([a-z])([A-Z])",r"\1 \2",name).replace("_"," ").capitalize() or "Assembly"
        title(im,label,"1 part" if item["parts"] == 1 else f"{item['parts']} parts")
        dx = (w-106)/len(self.stages)
        for j in range(len(self.stages)):
            ImageDraw.Draw(im).rectangle((53+j*dx,h*.9,46+(j+1)*dx,h*.9+8),
                                          ORANGE if j<=i else "#c2c0bb")
        return im

    def script(self,index,phase):
        w,h = self.box
        im = Image.new("RGB",self.box,INK)
        end = self.ends[index]
        start = self.ends[index-1] if index else 0
        # Scroll the same buffer through every checkpoint, without resetting
        # line numbers or exposing code from the next section.
        count = start+min(1,phase/.86)*(end-start)
        visible = max(2,(h*.815-127)/self.step)
        shift = max(0,count-visible)
        for j in range(int(shift),min(end,int(count)+1)):
            n,line = self.typed[j]
            y = round(155+self.step*(j-shift))
            code_line(im,n,line,y,self.pts,round((count-j)*len(line)) if j==int(count) else None)
        d = ImageDraw.Draw(im)
        d.rectangle((0,0,w,120),INK)
        title(im,self.filename,"Saved revisions" if self.recorded else "Reconstruction",PAPER,MUTED)
        d.line((45,119,w-46,119),"#4c4c4c",2)
        return im

    def editor(self,t):
        n = len(self.stages)
        u = min(n,t*n*1.1)
        i = min(n-1,int(u))
        phase = u-i
        lock = None
        if self.framing():
            k,small,full = self.framing()
            zoom = ease((u-k+.34)/.8)
            lock = tuple(round(a+(b-a)*zoom) for a,b in zip(small,full))
        if phase<.49 and i==0:
            right = self.reference()
        else:
            j = i-(phase<.49)
            right = self.stage(j,lock).copy()
            if i and .49<=phase<.66:
                right = Image.blend(self.stage(i-1,lock),right,ease((phase-.49)/.17))
            self.badge(right,j)
        return self.split(self.script(i,phase),right)

    def hero_rect(self):
        if self.stacked and self.cues:
            # Keep the title, caption and the slight CAD push-in clear of each other.
            top = max(137, self.h*.105)
            bottom = round(self.h*.87) - 42 - max(28, self.h*.036)
            return (self.w*.04, top, self.w*.92, bottom-top)
        return (self.w*.04,self.h*.123,self.w*.92,self.h*.735)

    def expand(self,panel,path,t):
        # Carry a single perspective across the moving panel edge.
        t = ease(t)
        w,h = self.size
        dx,dy = (round((a-b)*(1-t)) for a,b in zip(self.size,self.right))
        small = self.panel_rect()
        target = self.hero_rect()
        # In a stacked split the model is already at the top. Only the code
        # panel moves down. Landscape starts to the right of the code panel.
        offset = self.w-self.right[0]
        rect = [(x+d)*(1-t)+y*t for x,y,d in zip(small, target, (offset,0,0,0))]
        im = background(self.size).copy()
        self.model(im,path,rect)
        if self.stacked:
            im.paste(panel,(0,h-dy))
            ImageDraw.Draw(im).rectangle((0,h-dy,w,h-dy+4),ORANGE)
        else:
            im.paste(panel,(dx-panel.width,0))
            ImageDraw.Draw(im).rectangle((dx,0,dx+4,h),ORANGE)
        return im

    def orbit(self,t,prior=False):
        im = background(self.size).copy()
        self.model(im,self.turn_path(t,prior),self.hero_rect())
        title(im,"GLB" if self.high else "Model preview", self.story.get("to","") if not prior else "")
        return im

    @lru_cache(maxsize=1)
    def selected(self):
        im = background(self.size).copy()
        # Keep the pointer anchored to the same point in the object's bounds.
        if self.stacked:
            box = (45,.095*self.h,self.w-90,.49*self.h)
        else:
            box = (45,120,self.w*.565,self.h-260)
        x,y,w,h = self.model(im,self.turn_path(1,True),box)
        u,v = self.a.focus or (.5,.5)
        return im,round(x+u*w),round(y+v*h)

    def annotation(self,t):
        a = self.a
        w,h = self.size
        if a.interaction:
            im = Image.new("RGB",self.size,INK)
            path = self.work/("note-%04d.png" % (1+round(t*(self.tick(16)-self.tick(10)-1))))
            fit(im,path,(0,0,w,h))
            return im
        if a.annotation:
            pic = a.saved if a.saved and t>.66 else a.annotation
            im = Image.new("RGB",self.size,PAPER)
            src = picture(pic)
            z = 1+.40*ease((t-.03)/.28)*(1-ease((t-.55)/.11))
            x,y = (p*dim*(1-1/z) for p,dim in zip(a.focus or (.5,.5),src.size))
            detail = src.crop(tuple(map(round,(x,y,x+src.width/z,y+src.height/z))))
            detail = ImageOps.contain(detail,im.size,Image.Resampling.LANCZOS)
            im.paste(detail,((w-detail.width)//2,(h-detail.height)//2),detail)
            return im
        frame,px,py = self.selected()
        # Push in briefly on the actual pick, then hand off to the note.
        z = 1+(.22 if self.stacked else .26)*ease((t-.12)/.19)*(1-ease((t-.60)/.25))
        if z>1:
            area = (px*(1-1/z),py*(1-1/z),px+(w-px)/z,py+(h-py)/z)
            im = frame.resize(self.size,Image.Resampling.BICUBIC,box=area)
        else:
            im = frame.copy()
        if not self.stacked or z<=1:
            title(im,"Edit request","01")
        d = ImageDraw.Draw(im)
        left = 65 if self.stacked else round(.622*w)
        top = round(h*.62 if self.stacked else h*.30)
        ch = min(408,int(h*.295)) if self.stacked else 438
        right,bottom = w-65,top+ch
        if t>=.2:
            radius = int(27+8*(1-ease((t-.2)/.08)))
            d.ellipse((px-radius,py-radius,px+radius,py+radius),ORANGE,PAPER,4)
            text(im,px,py,"1",26,PAPER,"bold","mm")
        if t>.245:
            top += int(24*(1-ease((t-.245)/.12)))
            d.rounded_rectangle((left,top,right,bottom),28,INK)
            text(im,left+35,top+54,self.story.get("part","Note 01"),34,"#ff9159","bold",width=right-left-70)
            count = round(len(a.edit)*max(0,min(1,(t-.31)/.36)))
            paragraph(im,a.edit[:count]+("│" if count<len(a.edit) else ""),
                      (left+34,top+100,right-left-68,ch-215),47,PAPER)
            done = t>.86
            d.rounded_rectangle((right-278,bottom-95,right-32,bottom-24),37,MINT if done else ORANGE)
            text(im,right-155,bottom-60,"Sent" if done else "Ask agent",34,INK if done else PAPER,"bold","mm")
        u = ease(t/.20)
        v = ease((t-.69)/.17)
        x = int((.66*w*(1-u)+px*u)*(1-v)+(right-100)*v)
        y = int((.25*h*(1-u)+py*u)*(1-v)+(bottom-45)*v)
        if t<.31 or t>.67:
            cursor(im,x,y, (t-.2)/.105 if t<.31 else (t-.86)/.11)
        return im

    def edit_path(self,t):
        elapsed = max(0,round((self.tick(19)-self.tick(16))*t)+self.tick(16)-self.tick(self.turn_start))
        return self.turn_path(elapsed/(self.frames-1)) if self.a.joint else self.turn_path(0)

    def edit(self,t):
        w,h = self.box
        left = Image.new("RGB",self.box,INK)
        title(left,"Agent edit",self.filename,PAPER,MUTED)
        small = h<620
        paragraph(left,self.a.edit,(50,127 if small else 178,w-100,h//5),32 if small else 49,PAPER)
        y = int(h*.415 if not small else h*.49)
        d = ImageDraw.Draw(left)
        if not small:
            d.line((52,132,w-50,132),"#45494b",2)
        changed = t>=.54
        rows = self.diffs[int(changed)]
        rows = rows[:max(2,int((h*.88-y)/26))]
        step = min(self.step,int((h*.89-y)/len(rows)))
        for n,line in rows:
            if line!="…" and n>=0:
                d.rectangle((26,y-step//2,w-24,y+step//2),"#1b4336" if changed else "#422e26")
                d.rectangle((26,y-step//2,32,y+step//2),MINT if changed else "#ff835d")
            code_line(left,abs(n),line,y,min(self.pts,step-3))
            y += step
        old = self.turn_path(1,True)
        new = self.edit_path(t)
        go = (t-.77)/.23
        if go>0:
            return self.expand(left,new,go)
        def view(path):
            im = background(self.right).copy()
            self.model(im,path,self.panel_rect())
            return im
        right = view(new) if self.a.joint else wipe(view(old),view(new),(t-.54)/.17)
        title(right,self.story.get("part","Model edit"))
        label = self.story.get("from","Original")
        x,y = right.width//2,round(right.height*.89)
        if changed:
            text(right,x-53,y,label,43,"#595a59","bold","rm",x-90)
            text(right,x+53,y,self.story.get("to","Edited"),45,INK,"bold","lm",x-90)
            arrow = ImageDraw.Draw(right)
            arrow.line((x-26,y,x+24,y),INK,4)
            arrow.line((x+10,y-14,x+25,y,x+10,y+14),INK,4)
        else:
            text(right,x,y,label,43,INK,"bold","mm",right.width-82)
        return self.split(left,right)

    def finish(self,t,cad=False):
        a = self.a
        if cad:
            source,box = self.subject(a.cad)
            bg = source.getpixel((0,0))
            im = Image.new("RGB",self.size,bg[:3] if bg[3] else BLUE)
            x,y,w,h = self.hero_rect()
            s = 1+.036*ease(t)
            art = ImageOps.contain(source.crop(box),(int(w*s),int(h*s)),Image.Resampling.LANCZOS)
            im.paste(art,(int(x+(w-art.width)/2),int(y+(h-art.height)/2)),art)
            title(im,"STEP")
            return im
        if a.cycles:
            art = picture(a.cycles)
            im = Image.new("RGB",self.size,art.getpixel((0,0))[:3])
            z = 1+.045*(1-ease(t))
            fit(im,a.cycles,((1-z)*self.w/2,(1-z)*self.h/2,self.w*z,self.h*z),
                extend=getattr(a,"studio",False))
        else:
            im = background(self.size).copy()
            x,y,w,h = self.hero_rect()
            z = .034*ease(t)
            self.model(im,self.turn_path(1),(x-z*w/2,y-z*h/2,w*(1+z),h*(1+z)))
        tone = im.crop((20,20,400,136)).convert("L").resize((1,1)).getpixel((0,0))
        c = PAPER if tone<138 else INK
        label = im.copy()
        title(label,"Cycles" if a.cycles else "GLB" if self.high else "Model preview",
              "GLB materials" if a.cycles and self.high else "",c,c)
        if t<.49:
            return Image.blend(label,im,ease((t-.33)/.15))
        label = im.copy()
        if not a.no_brand:
            logo(im,51,82,self.engine,c,h=81)
        if a.footer:
            text(im,self.w-53,80,a.footer,41,c,"bold","rm",self.w-424)
        return Image.blend(label,im,ease((t-.49)/.16))

    def scenes(self):
        yield "intro",0,self.intro
        yield "build",2.25 if self.prior else 3,self.editor
        if not self.high and not self.prior and not self.a.cad and not self.a.cycles:
            yield "finish",21,self.finish
            return
        if self.prior:
            yield "inspect",8.5,lambda t:self.orbit(t,True)
            yield "note",10,self.annotation
            yield "edit",16,self.edit
        start = 19 if self.prior else 13
        yield "turn",start,lambda t:self.orbit(self.turn_phase(t))
        if self.a.cad:
            yield "cad",21+14/24 if self.prior else 18,lambda t:self.finish(t,True)
        end = (23.375 if self.prior else 22) if self.a.cad else (21+14/24 if self.prior else 18)
        yield "finish",end,self.finish

    def turn_phase(self,t):
        offset = (self.tick(19 if self.prior else 13)-self.tick(self.turn_start))/(self.frames-1)
        return offset+(1-offset)*t

    def cuts(self):
        shots = [(name,self.tick(start),draw) for name,start,draw in self.scenes()]
        for (name,start,draw),(_,end,_) in zip(shots,shots[1:]+[("",self.total,None)]):
            yield name,start,end,draw

    @lru_cache(maxsize=1)
    def timeline(self):
        # The proof, workers and serial encoder all use the same integer frame clock.
        frames = []
        for name,start,end,draw in self.cuts():
            count = end-start
            wipe_frames = min(9,count//4) if name in ("build","note","edit","cad","finish") else 0
            for i in range(count):
                transition = (start-1,(i+1)/wipe_frames) if i<wipe_frames else None
                frames.append((name,i/max(1,count-1),draw,transition))
        return frames

    def highlights(self):
        times = set()
        for name,start,end,_ in self.cuts():
            at = [.6]
            if name=="build":
                n = len(self.stages)
                at = [(i+.8)/(n*1.1) for i in range(n)] + [.92]
            elif name=="edit":
                at = [.35,.73,.84]
            elif name=="turn":
                at = [.22,.9]
            times.update(start+round(t*(end-start-1)) for t in at)
        return sorted(times)

    def proof_views(self, indices):
        # Stage framing needs the complete assembly, including its starting pose.
        paths = {self.stage_path(len(self.stages)-1)}
        if self.prior:
            paths.add(self.turn_path(1,True))
        todo = list(indices)
        while todo:
            name,t,_,transition = self.timeline()[todo.pop()]
            if transition:
                todo.append(transition[0])
            if name=="inspect":
                paths.add(self.turn_path(t,True))
            elif name=="turn":
                paths.add(self.turn_path(self.turn_phase(t)))
            elif name=="edit":
                paths.add(self.edit_path(t))
        return sorted(p.name for p in paths)

    def sample(self, index):
        name,t,draw,transition = self.timeline()[index]
        if name=="build" and (self.prior or self.high) and t>.90:
            last = len(self.stages)-1
            im = self.expand(self.script(last,1),self.stage_path(last),(t-.90)*10)
        else:
            im = draw(t)
        if transition:
            previous,phase = transition
            im = wipe(self.sample(previous)[1],im,phase)
        return name,im

    def _frames(self):
        jobs = getattr(self.a,"jobs",1)
        if jobs == 1:
            for i in range(self.total):
                yield self.sample(i)
            return
        # Bound outstanding images and always send frames to the encoder in order.
        with ThreadPoolExecutor(jobs) as pool:
            pending = deque()
            for i in range(self.total):
                pending.append(pool.submit(self.sample,i))
                if len(pending) >= 2*jobs:
                    yield pending.popleft().result()
            while pending:
                yield pending.popleft().result()

    def sequence(self, indices=None):
        frames = enumerate(self._frames()) if indices is None else ((i,self.sample(i)) for i in indices)
        for i,(name,im) in frames:
            for start,end,label in self.cues:
                if start <= i < end:
                    im = im.copy()
                    width = min(self.w-64,int(font(45,"bold").getlength(label))+62)
                    x = self.w//2
                    y = round(self.h*(.87 if self.stacked else .918))
                    if name=="note":
                        y = int(self.h*.91) if self.stacked else 83
                    ImageDraw.Draw(im).rounded_rectangle((x-width//2,y-42,x+width//2,y+42),14,INK)
                    text(im,x,y,label,45,PAPER,"bold","mm",width-36)
                    break
            yield im


def voiceover(film):
    """Generate words for the speech node and a separate timed mixing guide."""
    a = film.a
    speech = film.story.get("voice",{})
    if film.cues and not speech:
        return film.cues
    brand = film.engine.capitalize()
    noun = re.sub(r"(?<=[a-z])(?=[A-Z])"," ",a.title).lower()
    if a.duration<16 and not speech:
        return [(film.tick(.7),film.tick(14),f"Here's the {brand} script."),
                (film.tick(16),film.tick(26),"And here's the model.")]
    count = film.stages[-1]["parts"]
    build = f"A {brand} script defines the shapes and how they fit together."
    if count>1 and a.duration>=23:
        build += f" This {noun} has {count} parts."
    draft = dict(intro="It started with a photo." if a.photo else "Let's build this in 3D.",
                 build=build, inspect="", note=a.edit, edit="Here's the change in the script.", turn="",
                 cad="Now in CAD.", finish="And here's the final render." if a.cycles else "And here's the finished model.")
    cues = []
    for name,start,end,_ in film.cuts():
        words = speech.get(name,draft[name]) or ""
        if words.strip():
            pad = min(film.tick(.24),(end-start)//6)
            if name=="note":
                start += (end-start)//4
            cues.append((start+pad,end-pad," ".join(words.split())))
    return cues


def narration_files(film):
    cues = voiceover(film)
    if not cues or any(not 0<=start<end<=film.total or not words.strip() for start,end,words in cues):
        raise ValueError("Provide spoken text and keep each cue inside the video")
    return sidecars(cues, FPS)


def proof_sheet(film, indices):
    width = 288 if film.stacked else 432
    height = round(width*film.h/film.w)
    cols = min(4 if film.stacked else 3,len(indices))
    rows = (len(indices)+cols-1)//cols
    sheet = Image.new("RGB",((width+4)*cols-4,(height+37)*rows),INK)
    for n,(i,frame) in enumerate(zip(indices,film.sequence(indices))):
        x,y = n%cols*(width+4), n//cols*(height+37)
        label = f"{film.timeline()[i][0].upper()}   /   {i}   /   {i/FPS:.2f}s"
        text(sheet,x+9,y+17,label,15,PAPER,"mono",width=width-18)
        sheet.paste(frame.resize((width,height),Image.Resampling.LANCZOS),(x,y+34))
    with film.a.output.open("xb") as out:
        try:
            sheet.save(out,format="JPEG",quality=95)
        except BaseException:
            out.close()
            film.a.output.unlink(missing_ok=True)
            raise


def encode(film):
    a = film.a
    scripts = {} if a.proof else narration_files(film)
    if a.interaction:
        count = film.tick(16)-film.tick(10)
        # Only decode a local MP4/MOV. Ignore any embedded audio.
        subprocess.run(["ffmpeg","-nostdin","-loglevel","error","-protocol_whitelist","file",
                        "-f","mov","-i",str(a.interaction.resolve()),"-an","-frames:v",str(count),
                        "-vf",f"fps={FPS},scale={film.w}:{film.h}:force_original_aspect_ratio=decrease,"
                              "tpad=stop_mode=clone:stop_duration="+str(a.duration),
                        str(film.work/"note-%04d.png")],check=True)
    if a.proof:
        proof_sheet(film,a.proof)
        return
    # Encode away from the destination. An interrupted run must not advertise
    # a partial movie, or replace a movie created while frames were rendering.
    with tempfile.TemporaryDirectory(dir=a.output.parent) as tmp:
        path = Path(tmp)/"replay.mp4"
        cmd = ["ffmpeg","-nostdin","-loglevel","error","-f","rawvideo","-pix_fmt","rgb24",
               "-s",f"{film.w}x{film.h}","-r",str(FPS),"-i","pipe:0"]
        if a.audio:
            cmd += ["-i",str(a.audio.resolve()),"-map","0:v","-map","1:a:0","-af","apad","-c:a","aac","-b:a","160k"]
        cmd += ["-t",str(a.duration),"-c:v","libx264","-pix_fmt","yuv420p","-crf","17",
                "-preset","fast","-movflags","+faststart","-map_metadata","-1",str(path)]
        with subprocess.Popen(cmd, stdin=subprocess.PIPE) as proc:
            for im in film.sequence():
                proc.stdin.write(im.tobytes())
            proc.stdin.close()
            if proc.wait():
                raise ValueError("FFmpeg could not encode the replay")
        created = []
        try:
            for suffix,words in scripts.items():
                dest = a.output.with_suffix(suffix)
                with dest.open("x",encoding="utf8") as out:
                    created.append(dest)
                    out.write(words)
            with path.open("rb") as source, a.output.open("xb") as destination:
                created.append(a.output)
                shutil.copyfileobj(source,destination)
        except BaseException:
            for dest in created:
                dest.unlink(missing_ok=True)
            raise
        for dest in created[:-1]:
            print("Voice-over",dest)
