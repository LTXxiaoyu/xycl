from PIL import Image, ImageDraw, ImageFont
import os
out = os.path.join(os.path.dirname(__file__), '..', 'ios', 'Assets.xcassets', 'AppIcon.appiconset')
os.makedirs(out, exist_ok=True)
S = 1024
img = Image.new('RGBA', (S, S))
d = ImageDraw.Draw(img)
# vertical gradient
top = (18, 32, 28); bot = (9, 60, 46)
for y in range(S):
    t = y / (S - 1)
    d.line([(0, y), (S, y)], fill=(int(top[0]+(bot[0]-top[0])*t), int(top[1]+(bot[1]-top[1])*t), int(top[2]+(bot[2]-top[2])*t), 255))
# subtle grid pixels
for gy in range(0, S, 128):
    for gx in range(0, S, 128):
        if (gx//128 + gy//128) % 2 == 0:
            d.rectangle([gx+16, gy+16, gx+112, gy+112], fill=(255,255,255,8))
# grass block stylized isometric-ish square
d.rounded_rectangle([232, 232, 792, 792], radius=96, fill=(37, 99, 70, 255))
d.rounded_rectangle([264, 264, 760, 760], radius=72, fill=(52, 143, 92, 255))
d.rectangle([264, 264, 760, 392], fill=(96, 190, 96, 255))
d.rectangle([264, 360, 760, 408], fill=(58, 130, 72, 255))
# text XY
try:
    font = ImageFont.truetype(r'C:\Windows\Fonts\arialbd.ttf', 300)
except Exception:
    font = ImageFont.load_default()
text = 'XY'
bbox = d.textbbox((0, 0), text, font=font)
tw, th = bbox[2]-bbox[0], bbox[3]-bbox[1]
d.text(((S-tw)//2 - bbox[0], 410 - bbox[1]), text, font=font, fill=(255, 255, 255, 255))
# small bar
d.rounded_rectangle([360, 700, 664, 724], radius=12, fill=(150, 230, 180, 255))
img.save(os.path.join(out, 'AppIcon.png'))
print('icon written', os.path.join(out, 'AppIcon.png'))
