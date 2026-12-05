#!/usr/bin/env python3
"""Собирает тему GRUB «Amber» в ./amber и рисует превью (preview.png).

  python3 build.py [кадр-обоев.png]

Фон — кадр живых обоев (размытый и затемнённый), панель — «стекло» из 9 кусков,
выделение — янтарная плашка, иконки — из JetBrainsMono Nerd Font, шрифты — Rubik (кириллица).
"""
import os
import subprocess
import sys

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "amber")
W, H = 2560, 1440
ACCENT = (245, 160, 90)
FG = (244, 231, 218)
RUBIK = "/usr/share/fonts/TTF/Rubik%5Bwght%5D.ttf"
NERD = "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf"
MONO = "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf"
RANGE = "0x20-0x7e,0xa0-0x17f,0x400-0x45f,0x2013-0x2014,0x2022-0x2026,0x2190-0x2193"

# панель меню (должно совпадать с theme.txt)
PANEL_W, PANEL_H = 820, 360
ITEM_H, ITEM_SP = 58, 10
R = 28  # радиус углов панели
SR = 18  # радиус углов выделения


def background(src):
    if src and os.path.exists(src):
        im = Image.open(src).convert("RGB").resize((W, H), Image.LANCZOS)
    else:
        im = Image.new("RGB", (W, H), (26, 17, 12))
    im = im.filter(ImageFilter.GaussianBlur(28))
    # затемнить, сильнее к краям (виньетка), чтобы меню читалось
    dark = Image.new("RGB", (W, H), (14, 9, 6))
    im = Image.blend(im, dark, 0.45)
    vig = Image.new("L", (W, H), 0)
    d = ImageDraw.Draw(vig)
    for i in range(60):
        k = i / 60
        d.ellipse([-W * 0.25 + k * W * 0.3, -H * 0.35 + k * H * 0.3, W * 1.25 - k * W * 0.3, H * 1.35 - k * H * 0.3], fill=int(255 * k))
    vig = vig.filter(ImageFilter.GaussianBlur(120))
    im = Image.composite(im, dark, vig)
    # лёгкий шум против полос на градиентах
    noise = Image.effect_noise((W, H), 6).convert("RGB")
    im = Image.blend(im, noise, 0.025)
    return im


def rounded(size, radius, fill, outline=None, width=0):
    s = 4  # суперсэмплинг для гладких углов
    w, h = size
    im = Image.new("RGBA", (w * s, h * s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([0, 0, w * s - 1, h * s - 1], radius * s, fill=fill, outline=outline, width=width * s)
    return im.resize(size, Image.LANCZOS)


def nine(img, prefix, corner):
    """Разрезать картинку на 9 частей для *_pixmap_style."""
    w, h = img.size
    c = corner
    parts = {
        "nw": (0, 0, c, c), "n": (c, 0, w - c, c), "ne": (w - c, 0, w, c),
        "w": (0, c, c, h - c), "c": (c, c, w - c, h - c), "e": (w - c, c, w, h - c),
        "sw": (0, h - c, c, h), "s": (c, h - c, w - c, h), "se": (w - c, h - c, w, h),
    }
    for k, box in parts.items():
        img.crop(box).save(os.path.join(OUT, f"{prefix}_{k}.png"))


def icon(glyph, name, color=FG, size=44):
    f = ImageFont.truetype(NERD, size)
    im = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.text((32, 33), glyph, font=f, fill=color + (255,), anchor="mm")
    im.save(os.path.join(OUT, "icons", f"{name}.png"))


def mkfont(name, size, bold=False, src=RUBIK):
    """Файл без пробелов (grub-mkconfig грузит *.pf2 циклом в shell). Имя внутри — «Amber<name> …»."""
    out = os.path.join(OUT, f"amber-{name.lower().replace(' ', '-')}.pf2")
    cmd = ["grub-mkfont", "-s", str(size), "-n", "Amber" + name.replace(" ", ""), "-r", RANGE, "-o", out]
    if bold:
        cmd.insert(1, "-b")
    subprocess.run(cmd + [src], check=True)


def main():
    os.makedirs(os.path.join(OUT, "icons"), exist_ok=True)
    src = sys.argv[1] if len(sys.argv) > 1 else None
    bg = background(src)
    bg.save(os.path.join(OUT, "background.png"), optimize=True)

    # стеклянная панель: полупрозрачный тёплый фон + тонкая янтарная кромка
    panel = rounded((96, 96), R, fill=(26, 17, 12, 200), outline=(245, 160, 90, 70), width=2)
    nine(panel, "menu", 32)
    # выделенный пункт — янтарная плашка
    sel = rounded((64, 64), SR, fill=ACCENT + (255,))
    nine(sel, "select", 24)

    # иконки по классам пунктов меню (--class)
    for glyph, names in [
        ("\uf303", ["arch", "archlinux"]),                  # логотип Arch
        ("\ue70f", ["windows", "windows10", "windows11"]),  # логотип Windows
        ("\uf17c", ["gnu-linux", "linux", "gnu", "os"]),    # Tux
        ("\uf013", ["uefi-firmware", "efi", "settings"]),   # шестерёнка
        ("\uf011", ["shutdown", "reboot"]),
        ("\uf2db", ["memtest", "memtest86"]),               # микросхема
        ("\uf7d9", ["recovery"]),
    ]:
        for n in names:
            icon(glyph, n)

    mkfont("Regular 24", 24)
    mkfont("Bold 24", 24, bold=True)
    mkfont("Bold 44", 44, bold=True)
    mkfont("Regular 18", 18)
    mkfont("Mono 18", 18, src=MONO)
    preview(bg)


def preview(bg):
    """Примерно как GRUB нарисует меню (для проверки вёрстки без перезагрузки)."""
    im = bg.convert("RGBA")
    f24 = ImageFont.truetype(RUBIK, 24)
    f24b = ImageFont.truetype(RUBIK, 24)
    f24b.set_variation_by_axes([600])
    f44 = ImageFont.truetype(RUBIK, 44)
    f44.set_variation_by_axes([700])
    f18 = ImageFont.truetype(RUBIK, 18)
    px, py = W // 2 - PANEL_W // 2, H // 2 - PANEL_H // 2
    panel = Image.open(os.path.join(OUT, "menu_c.png"))
    # собрать панель из углов/краёв
    full = rounded((PANEL_W, PANEL_H), R, fill=(26, 17, 12, 200), outline=(245, 160, 90, 70), width=2)
    im.alpha_composite(full, (px, py))
    d = ImageDraw.Draw(im)
    d.text((W // 2, py - 60), "Amber", font=f44, fill=ACCENT, anchor="mm")
    items = [("arch", "Arch Linux"), ("arch", "Advanced options for Arch Linux"), ("windows", "Windows Boot Manager"), ("uefi-firmware", "UEFI Firmware Settings")]
    y = py + 26
    for i, (cls, text) in enumerate(items):
        x = px + 24
        if i == 0:
            im.alpha_composite(rounded((PANEL_W - 48, ITEM_H), SR, fill=ACCENT + (255,)), (x, y))
        ic = Image.open(os.path.join(OUT, "icons", f"{cls}.png")).resize((34, 34), Image.LANCZOS)
        if i == 0:
            # тёмная иконка на янтарном
            r, g, b, a = ic.split()
            ic = Image.merge("RGBA", (r.point(lambda _: 43), g.point(lambda _: 26), b.point(lambda _: 14), a))
        im.alpha_composite(ic, (x + 18, y + (ITEM_H - 34) // 2))
        d.text((x + 70, y + ITEM_H // 2), text, font=f24b if i == 0 else f24, fill=(43, 26, 14) if i == 0 else (215, 197, 180), anchor="lm")
        y += ITEM_H + ITEM_SP
    d.text((W // 2, py + PANEL_H + 46), "Загрузка через 5 с", font=f18, fill=(191, 168, 148), anchor="mm")
    d.text((W // 2, H - 70), "Стрелки  выбор     ·     Enter  загрузить     ·     E  правка     ·     C  консоль", font=f18, fill=(150, 130, 112), anchor="mm")
    im.convert("RGB").resize((W // 2, H // 2), Image.LANCZOS).save(os.path.join(HERE, "preview.png"))


if __name__ == "__main__":
    main()
