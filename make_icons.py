from PIL import Image, ImageDraw, ImageFilter
import math
S = 1024

def lerp(a, b, t): return tuple(int(a[i] + (b[i]-a[i])*t) for i in range(3))
AQUA, VIOLET, ROSE = (62,230,211), (138,123,255), (255,111,174)

def grad(w, h, stops):
    img = Image.new("RGB", (w, h))
    px = img.load()
    for y in range(h):
        for x in range(w):
            t = (x/w*0.35 + y/h*0.65)
            seg = min(int(t*(len(stops)-1)), len(stops)-2)
            lt = t*(len(stops)-1) - seg
            px[x, y] = lerp(stops[seg], stops[seg+1], max(0, min(1, lt)))
    return img

def funnel_mask(size, scale=1.0, cy=0.0):
    m = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(m)
    c = size/2
    top, mid, bot = size*0.27, size*0.56, size*0.80
    hw_top, hw_neck = size*0.30*scale, size*0.065*scale
    pts = []
    n = 40
    for i in range(n+1):          # right wall, curved
        t = i/n; y = top + (mid-top)*t
        e = t*t*(3-2*t)
        pts.append((c + hw_top + (hw_neck-hw_top)*e, y))
    pts.append((c + hw_neck, bot))
    pts.append((c - hw_neck, bot))
    for i in range(n, -1, -1):
        t = i/n; y = top + (mid-top)*t
        e = t*t*(3-2*t)
        pts.append((c - hw_top - (hw_neck-hw_top)*e, y))
    d.polygon(pts, fill=255)
    d.ellipse([c-hw_top, top-size*0.04, c+hw_top, top+size*0.04], fill=255)
    d.rounded_rectangle([c-hw_neck, mid, c+hw_neck, bot], radius=int(hw_neck), fill=255)
    return m

def dots_mask(size):
    m = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(m)
    c = size/2
    for dx, dy, r in [(-0.20,0.14,0.032),(0,0.10,0.036),(0.20,0.14,0.032),(-0.07,0.185,0.02),(0.09,0.19,0.02)]:
        d.ellipse([c+size*dx-size*r, size*dy-size*r, c+size*dx+size*r, size*dy+size*r], fill=255)
    return m

def glyph(size, stops=(AQUA, VIOLET, ROSE), gray=False):
    fill = grad(size, size, [(150,150,160),(120,120,130),(95,95,105)] if gray else list(stops))
    out = Image.new("RGBA", (size, size), (0,0,0,0))
    out.paste(fill, (0,0), funnel_mask(size))
    out.paste(fill, (0,0), dots_mask(size))
    # inner rim highlight
    hl = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(hl); c = size/2
    d.ellipse([c-size*0.25, size*0.255, c+size*0.25, size*0.325], fill=70)
    out.alpha_composite(Image.merge("RGBA", (Image.new("L",(size,size),255),)*3 + (hl,)))
    return out

# app icon: dark squircle + glow + glyph
bg = Image.new("RGBA", (S, S), (0,0,0,0))
sq = Image.new("L", (S, S), 0)
ImageDraw.Draw(sq).rounded_rectangle([40,40,S-40,S-40], radius=230, fill=255)
base = grad(S, S, [(24,22,52),(14,12,34),(10,9,26)])
bg.paste(base, (0,0), sq)
glow = Image.new("RGBA", (S, S), (0,0,0,0))
ImageDraw.Draw(glow).ellipse([S*0.2, S*0.3, S*0.8, S*0.9], fill=(110,100,255,120))
glow = glow.filter(ImageFilter.GaussianBlur(120))
gm = Image.new("RGBA", (S, S), (0,0,0,0)); gm.paste(glow, (0,0), sq)
bg.alpha_composite(gm)
bg.alpha_composite(glyph(S))
edge = Image.new("RGBA", (S, S), (0,0,0,0))
ImageDraw.Draw(edge).rounded_rectangle([40,40,S-40,S-40], radius=230, outline=(255,255,255,40), width=6)
bg.alpha_composite(edge)

app = bg.resize((256,256), Image.LANCZOS)
app.save("assets/icon.png")
app.save("build/icon.ico", sizes=[(256,256),(128,128),(64,64),(48,48),(32,32),(24,24),(16,16)])

# tray icons: glyph only, tight crop for legibility at 16-32px
def tray(gray):
    g = glyph(S, gray=gray)
    bbox = g.getbbox(); g = g.crop(bbox)
    side = max(g.size); canvas = Image.new("RGBA", (side, side), (0,0,0,0))
    canvas.paste(g, ((side-g.width)//2, (side-g.height)//2))
    return canvas.resize((64,64), Image.LANCZOS)
tray(False).save("assets/tray-on.png")
tray(True).save("assets/tray-off.png")
print("ok")
