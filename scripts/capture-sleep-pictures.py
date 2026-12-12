#!/usr/bin/env python3
"""Sleep pictures captures (pw6, portrait): the Sleep screen page (Settings →
Display → Sleep screen) with one picture ready, and the sleep screen showing
that picture, filled and fitted (Home shows through Fit's bars), a
transparent picture over Home and on white (its own folder, state/clear),
an open book's cover, fitted and filling the screen, the Sleep screen page
(it now links to its Pictures subpage), the subpage at Order=Selected with
its Picture set, and its picker open as a grid of thumbnails (its own
folder, state/picker, with distinctly patterned pictures so the cells read:
a book cover, a disc, stripes and a cross, the cover checked), and the
Sleep screen page with the only picture in a subfolder (its own folder,
state/nested), whose note says subfolders aren't used.

Run `cargo build` first. Output and disposable state stay under
screenshots/sleep-pictures; the sleep folder is state/sleep, beside each
scene's data folder.
"""
import shutil
import struct
import zlib

import sim

OUT = sim.out_dir('sleep-pictures', clean=True)
DEVICE = 'pw6'
# Where Display's Sleep screen row is in portrait.
SLEEP_ROW = (636, 1170)
# Where the Sleep page's Pictures link row is in portrait: below the top
# bar, Show's note, the cover switch and the cover-background choice.
PICTURES_ROW = (636, 845)
# Where the Pictures page's Picture row is in portrait (under Order): below
# the top bar and Order's segments.
PICTURE_ROW = (636, 480)


def png_gray(path, w, h, pixel):
    """A grayscale PNG whose pixel (x, y) is `pixel(x, y)`."""
    rows = []
    for y in range(h):
        row = bytearray([0])
        for x in range(w):
            row += bytes([pixel(x, y), 255])
        rows.append(bytes(row))

    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))

    header = struct.pack('>IIBBBBB', w, h, 8, 4, 0, 0, 0)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', header) + chunk(b'IDAT', zlib.compress(b''.join(rows))) + chunk(b'IEND', b''))


def transparent_png(path, w=600, h=800):
    """A dark disc with a light ring on a see-through square."""
    def pixel(x, y):
        d = ((x - w / 2) ** 2 + (y - h / 2) ** 2) ** 0.5
        return (40, 255) if d < 200 else (230, 255) if d < 240 else (0, 0)

    # Gray+alpha rows, like png_gray but with the disc's alpha.
    rows = []
    for y in range(h):
        row = bytearray([0])
        for x in range(w):
            row += bytes(pixel(x, y))
        rows.append(bytes(row))

    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))

    header = struct.pack('>IIBBBBB', w, h, 8, 4, 0, 0, 0)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', header) + chunk(b'IDAT', zlib.compress(b''.join(rows))) + chunk(b'IEND', b''))


def capture(name, steps, settings, state=OUT / 'state', library=None):
    data = sim.state(state / name, library, settings)
    sim.run(OUT / f'{name}.png', steps, data, library, device=DEVICE, quiet=False)


if __name__ == '__main__':
    w, h, dpi = sim.DEVICES[DEVICE]
    s = sim.Screen(w, h, dpi)
    folder = OUT / 'state' / 'sleep'
    folder.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(sim.FIXTURES / 'markdown-cover.png', folder / 'cover.png')
    pictures = {'sleep_show': 'pictures'}
    # From Home, whose library worker prepares the pictures.
    display = [*sim.tap(sim.settings_button_center(s.size, dpi)), *sim.tap(sim.settings_row_center(s.size, dpi, 1))]
    capture('display', display, pictures)
    # Settled, so the note counts the picture.
    capture('page', [*display, *s.tap(*SLEEP_ROW), '--settle'], pictures)
    capture('sleep-fill', ['--sleep'], pictures)
    capture('sleep-fit', ['--sleep'], {**pictures, 'sleep_fit': 'fit'})
    # Its own state folder, so its sleep folder holds only the transparent picture.
    clear = OUT / 'state' / 'clear'
    (clear / 'sleep').mkdir(parents=True, exist_ok=True)
    transparent_png(clear / 'sleep' / 'disc.png')
    capture('sleep-transparent', ['--sleep'], pictures, clear)
    capture('sleep-white', ['--sleep'], {**pictures, 'sleep_background': 'white'}, clear)
    books = OUT / 'books'
    books.mkdir(exist_ok=True)
    shutil.copyfile(sim.FIXTURES / 'library2.epub', books / 'library2.epub')
    # Opened from Home, so the sleep screen shows its cover.
    book = ['--settle', *s.tap(188, 470), '--settle', '--sleep']
    capture('cover-fit', book, {}, library=books)
    capture('cover-fill', book, {'sleep_cover_fit': 'fill'}, library=books)
    # Selected, with a picture pinned: the Sleep page linking to the
    # Pictures subpage, the subpage, then the picker open as a grid. Its
    # own folder holds distinct pictures — the book cover, a disc (the
    # transparent one's opaque twin), horizontal stripes and a cross — so
    # the cells and the check on the cover read at a glance.
    picker_folder = OUT / 'state' / 'picker'
    (picker_folder / 'sleep').mkdir(parents=True, exist_ok=True)
    shutil.copyfile(sim.FIXTURES / 'markdown-cover.png', picker_folder / 'sleep' / 'cover.png')
    png_gray(picker_folder / 'sleep' / 'disc.png', 300, 400,
             lambda x, y: 40 if (x - 150) ** 2 + (y - 200) ** 2 < 110 ** 2 else 230 if (x - 150) ** 2 + (y - 200) ** 2 < 140 ** 2 else 255)
    png_gray(picker_folder / 'sleep' / 'stripes.png', 300, 400,
             lambda x, y: 30 if y % 100 < 50 else 220)
    png_gray(picker_folder / 'sleep' / 'cross.png', 300, 400,
             lambda x, y: 60 if 130 < x < 170 or 180 < y < 220 else 240)
    selected = {**pictures, 'sleep_order': 'selected', 'sleep_picture': 'cover.png'}
    sleep = [*display, *s.tap(*SLEEP_ROW), '--settle']
    subpage = [*sleep, *s.tap(*PICTURES_ROW), '--settle']
    capture('page-selected', sleep, selected, picker_folder)
    capture('options-selected', subpage, selected, picker_folder)
    capture('picker', [*subpage, *s.tap(*PICTURE_ROW), '--settle'], selected, picker_folder)
    # The only picture in a subfolder: none ready, and the note says why.
    nested = OUT / 'state' / 'nested'
    (nested / 'sleep' / 'Holiday').mkdir(parents=True, exist_ok=True)
    shutil.copyfile(sim.FIXTURES / 'markdown-cover.png', nested / 'sleep' / 'Holiday' / 'cover.png')
    capture('page-subfolder', sleep, pictures, nested)
    print('captured', sorted(p.name for p in OUT.glob('*.png')))
