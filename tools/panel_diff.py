import sys
from PIL import Image, ImageChops


def panel_rect(path):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    px = im.load()
    xs, ys = [], []
    for y in range(0, h, 2):
        for x in range(0, w, 2):
            r, g, b = px[x, y]
            # 米色表盘面：偏黄、亮度中等
            if 70 < r < 225 and 60 < g < 215 and b < r - 8 and (r + g) / 2 > 90:
                xs.append(x)
                ys.append(y)
    if not xs:
        return None, im
    return (min(xs), min(ys), max(xs) + 1, max(ys) + 1), im


a_path, b_path = sys.argv[1], sys.argv[2]
out = sys.argv[3]
ra, ia = panel_rect(a_path)
rb, ib = panel_rect(b_path)
print("A panel rect", ra, "size", (ra[2] - ra[0], ra[3] - ra[1]))
print("B panel rect", rb, "size", (rb[2] - rb[0], rb[3] - rb[1]))

ca = ia.crop(ra).resize((720, 400), Image.LANCZOS)
cb = ib.crop(rb).resize((720, 400), Image.LANCZOS)
ca.save(out.replace(".png", "_a.png"))
cb.save(out.replace(".png", "_b.png"))

diff = ImageChops.difference(ca, cb).convert("L")
diff = diff.point(lambda v: 255 if v > 60 else 0)
diff.save(out)
print("saved", out)
# 统计差异像素
print("diff pixels:", sum(1 for p in diff.getdata() if p))
