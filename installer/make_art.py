"""Makes the icon and installer pictures from two snapshots of Ume. Needs Pillow.

From the project folder, with a debug build:
  target/debug/vrtalk.exe --snapshot face.png --scene white --close --gesture love --zoom 2.35 --frames 50 --hour 10
  target/debug/vrtalk.exe --snapshot page.png --art --scene sakura --outfit skirt --gesture setup --frames 50 --hour 10
  python installer/make_art.py face.png page.png
"""
import sys
from PIL import Image, ImageChops, ImageEnhance, ImageDraw, ImageFilter

S = 1024
shot = Image.open(sys.argv[1]).convert("RGB")
# A square around her face, clear of the app's own buttons.
left, top, side = 38, 92, 324
face = shot.crop((left, top, left + side, top + side)).resize((S, S), Image.LANCZOS)

# The white around her, found from the top edge inwards, so white inside her eyes is kept.
seen = face.copy()
for x in (2, S // 2, S - 3):
    if min(seen.getpixel((x, 2))) > 240:
        ImageDraw.floodfill(seen, (x, 2), (255, 0, 255), thresh=30)
for y in range(0, S, 32):
    for x in (2, S - 3):
        if min(seen.getpixel((x, y))) > 245:
            ImageDraw.floodfill(seen, (x, y), (255, 0, 255), thresh=30)
r, g, b = seen.split()
outside = ImageChops.multiply(ImageChops.multiply(r.point(lambda v: 255 * (v == 255)), g.point(lambda v: 255 * (v == 0))), b.point(lambda v: 255 * (v == 255)))
# Gaps between strands of hair are closed off from the edge; away from her face, white is backdrop.
white = Image.eval(ImageChops.darker(ImageChops.darker(*face.split()[:2]), face.split()[2]), lambda v: 255 * (v >= 250))
ImageDraw.Draw(white).rectangle((S * 0.2, S * 0.3, S * 0.78, S), fill=0)
outside = ImageChops.lighter(outside, white)
outside = outside.filter(ImageFilter.MaxFilter(9)).filter(ImageFilter.GaussianBlur(2))


def gradient(w, h, a, b):
    column = Image.new("RGB", (1, h))
    for y in range(h):
        t = y / (h - 1)
        column.putpixel((0, y), tuple(round(p + (q - p) * t) for p, q in zip(a, b)))
    return column.resize((w, h))


# Multiplying the backdrop in keeps the soft edges of her hair.
back = gradient(S, S, (214, 206, 255), (255, 206, 226))
her = ImageEnhance.Brightness(ImageEnhance.Color(face).enhance(1.25)).enhance(1.05)
picture = Image.composite(ImageChops.multiply(face, back), her, outside)

mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle((0, 0, S - 1, S - 1), 220, fill=255)
icon = picture.convert("RGBA")
icon.putalpha(mask)
icon.resize((256, 256), Image.LANCZOS).save("assets/icon.png")
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
images = [icon.resize((n, n), Image.LANCZOS) for n in sizes]
images[-1].save("assets/icon.ico", sizes=[(n, n) for n in sizes], append_images=images[:-1])

# The first and last installer pages: the whole scene, with the text over the sky on the right.
page = Image.open(sys.argv[2]).convert("RGB").resize((493, 312), Image.LANCZOS)
page.save("installer/dialog.bmp")
# The strip above the other pages, in the colours of that sky.
banner = gradient(493, 58, (255, 222, 234), (255, 246, 240))
small = icon.resize((48, 48), Image.LANCZOS)
banner.paste(small, (438, 5), small)
banner.save("installer/banner.bmp")
