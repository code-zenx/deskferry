#!/usr/bin/env python3
"""Draw every picture in the README, in a dark and a light theme.

    python3 contrib/make-diagrams.py

Writes docs/images/{desk,arch,stack}-{dark,light}.svg. Edit the data below and
run it again; nothing else to install.
"""

from pathlib import Path
from xml.sax.saxutils import escape

OUT = Path(__file__).resolve().parent.parent / "docs" / "images"
SANS = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Helvetica, Arial, sans-serif"
MONO = "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace"

THEMES = {
    "dark": dict(bg="#0d1117", card="#161b22", line="#30363d", chip="#21262d", text="#e6edf3",
                 muted="#8b949e", accent="#8b8cf8", green="#3fb950", blue="#58a6ff"),
    "light": dict(bg="#ffffff", card="#f6f8fa", line="#d0d7de", chip="#eaeef2", text="#1f2328",
                  muted="#59636e", accent="#5b5bd6", green="#1a7f37", blue="#0969da"),
}


class Svg:
    def __init__(self, w, h, t):
        self.t, self.parts = t, []
        self.head = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">'
                     f'<rect width="{w}" height="{h}" rx="16" fill="{t["bg"]}"/>')

    def box(self, x, y, w, h, fill, stroke=None, dash=False, r=12, width=1.5):
        stroke = stroke or self.t["line"]
        d = ' stroke-dasharray="6 5"' if dash else ""
        self.parts.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" '
                          f'stroke="{stroke}" stroke-width="{width}"{d}/>')

    def text(self, x, y, s, size=14, color=None, weight=400, mono=False, anchor="start"):
        font = MONO if mono else SANS
        self.parts.append(f'<text x="{x}" y="{y}" font-family="{font}" font-size="{size}" font-weight="{weight}" '
                          f'fill="{color or self.t["text"]}" text-anchor="{anchor}">{escape(s)}</text>')

    def chip(self, x, y, w, main, sub=None, h=None):
        h = h or (50 if sub else 36)
        self.box(x, y, w, h, self.t["chip"], self.t["chip"], r=8)
        cx = x + w / 2
        if sub:
            self.text(cx, y + 21, main, 13, weight=600, anchor="middle")
            self.text(cx, y + 39, sub, 11, self.t["muted"], anchor="middle")
        else:
            self.text(cx, y + h / 2 + 5, main, 13, weight=600, anchor="middle")

    def arrow(self, x1, x2, y, color, both=False):
        """A dashed arrow from x1 to x2, head at x2 (and at x1 too if both)."""
        head = 8 if x2 > x1 else -8
        start = x1 + head if both else x1
        self.parts.append(f'<line x1="{start}" y1="{y}" x2="{x2 - head}" y2="{y}" stroke="{color}" '
                          f'stroke-width="2" stroke-dasharray="6 5"/>')
        self.parts.append(f'<path d="M{x2} {y} L{x2 - head} {y - 5} L{x2 - head} {y + 5} Z" fill="{color}"/>')
        if both:
            self.parts.append(f'<path d="M{x1} {y} L{x1 + head} {y - 5} L{x1 + head} {y + 5} Z" fill="{color}"/>')

    def pointer(self, x, y, faded=False):
        """A mouse pointer with its tip at (x, y)."""
        pts = [(0, 0), (0, 17), (4.5, 13), (7.5, 20), (10, 19), (7, 12.5), (13, 12.5)]
        d = "M" + " L".join(f"{x + px} {y + py}" for px, py in pts) + " Z"
        alpha = ' opacity="0.45"' if faded else ""
        self.parts.append(f'<path d="{d}" fill="{self.t["text"]}" stroke="{self.t["bg"]}" '
                          f'stroke-width="1.5" stroke-linejoin="round"{alpha}/>')

    def save(self, name):
        (OUT / name).write_text(self.head + "".join(self.parts) + "</svg>\n")


def desk(theme):
    """What it does, in one look: three screens, one keyboard and mouse."""
    t = THEMES[theme]
    s = Svg(1000, 350, t)
    top, w, h = 56, 230, 150

    def monitor(x, title, sub, main=False):
        s.box(x, top, w, h, t["card"], t["accent"] if main else t["line"], width=2 if main else 1.5)
        s.box(x + 10, top + 10, w - 20, h - 20, t["chip"], t["chip"], r=6)
        s.text(x + w / 2, top + h / 2 - 2, title, 18, weight=700, anchor="middle")
        s.text(x + w / 2, top + h / 2 + 20, sub, 12, t["muted"], anchor="middle")
        mid = x + w / 2
        s.box(mid - 12, top + h, 24, 16, t["line"], t["line"], r=0)
        s.box(mid - 44, top + h + 16, 88, 7, t["line"], t["line"], r=3)

    monitor(50, "Windows", "follows the Mac")
    monitor(385, "Mac", "where you type", main=True)
    monitor(720, "Linux", "follows the Mac")

    # The cursor leaves the Mac's right edge and turns up on Linux.
    s.pointer(583, 118)
    s.pointer(742, 118, faded=True)
    s.arrow(602, 734, 128, t["accent"])
    s.text(667.5, 92, "push the cursor", 12, t["accent"], 600, anchor="middle")
    s.text(667.5, 108, "off the edge", 12, t["accent"], 600, anchor="middle")
    # The clipboard goes both ways.
    s.arrow(290, 375, 128, t["green"], both=True)
    s.text(332.5, 92, "copy here,", 12, t["green"], 600, anchor="middle")
    s.text(332.5, 108, "paste there", 12, t["green"], 600, anchor="middle")

    # One keyboard and mouse, in front of the Mac.
    kx, ky = 397, 252
    s.box(kx, ky, 180, 46, t["card"], t["line"], r=8)
    for row in range(2):
        for col in range(11):
            s.box(kx + 10 + col * 14.6, ky + 8 + row * 12, 11, 8, t["chip"], t["chip"], r=2, width=0)
    s.box(kx + 50, ky + 32, 80, 7, t["chip"], t["chip"], r=2, width=0)
    s.box(590, ky + 1, 28, 44, t["card"], t["line"], r=14)
    s.parts.append(f'<line x1="604" y1="{ky + 5}" x2="604" y2="{ky + 17}" stroke="{t["line"]}" stroke-width="1.5"/>')
    s.text(500, 330, "one keyboard, one mouse, one clipboard", 13, t["muted"], anchor="middle")
    s.save(f"desk-{theme}.svg")


def arch(theme):
    """Who talks to whom: the Mac, its devices, and the three QUIC lanes between them."""
    t = THEMES[theme]
    s = Svg(1000, 400, t)

    def machine(x, title, sub, chips):
        s.box(x, 24, 280, 352, t["card"])
        s.text(x + 24, 62, title, 19, weight=700)
        s.text(x + 24, 86, sub, 13, t["green"])
        for i, (main, small) in enumerate(chips):
            s.chip(x + 24, 112 + i * 84, 232, main, small, h=62)

    machine(20, "DeskFerry on the Mac", "server · menu bar app", [
        ("Keyboard & mouse", "captured at the screen edge"),
        ("Virtual display", "streamed as hardware HEVC"),
        ("View Screen window", "plays a device's screen"),
    ])
    machine(700, "DeskFerry on devices", "Linux · Windows · daemon", [
        ("Keyboard & mouse", "replayed as if typed here"),
        ("Extended display", "hardware HEVC decode"),
        ("Screen & sound", "H.264 · Opus, when viewed"),
    ])

    s.box(322, 24, 356, 352, t["bg"], t["line"], dash=True, r=14)
    s.text(500, 56, "Your LAN · QUIC · TLS 1.3", 16, t["accent"], 700, anchor="middle")
    s.text(500, 78, "pinned certificates · no cloud, no relay", 12, t["muted"], anchor="middle")
    lanes = [
        ("Input link", "datagrams: pointer · pings", "streams: keys · clipboard", t["green"], "both"),
        ("Extended display", "its own connection", "Mac → device · HEVC frames", t["accent"], "right"),
        ("View Screen", "its own connection", "device → Mac · H.264 + Opus", t["blue"], "left"),
    ]
    for i, (name, a, b, color, way) in enumerate(lanes):
        y = 100 + i * 84
        s.box(344, y, 312, 68, t["card"], color, r=10)
        s.text(500, y + 24, name, 15, weight=700, anchor="middle")
        s.text(500, y + 43, a, 11, color, mono=True, anchor="middle")
        s.text(500, y + 59, b, 11, color, mono=True, anchor="middle")
        mid, mac, dev = y + 34, 302, 698
        if way == "both":  # out to both machines
            s.arrow(344, mac, mid, color)
            s.arrow(656, dev, mid, color)
        elif way == "right":  # Mac to device
            s.arrow(mac, 342, mid, color)
            s.arrow(656, dev, mid, color)
        else:  # device to Mac
            s.arrow(dev, 658, mid, color)
            s.arrow(344, mac, mid, color)
    s.text(500, 358, "a one-time invite pairs a new device", 12, t["muted"], anchor="middle")
    s.save(f"arch-{theme}.svg")


def stack(theme):
    """What each system is built on, and the core they share."""
    t = THEMES[theme]
    cols = ["INPUT", "CLIPBOARD", "SCREEN", "VIDEO", "SOUND"]
    rows = [
        ("macOS", "server · menu bar app", [
            ("CGEventTap", "captures input"), ("NSPasteboard", "text · images"),
            ("ScreenCaptureKit", "CGVirtualDisplay"), ("VideoToolbox", "HEVC out · H.264 in"),
            ("AudioQueue", "AudioToolbox Opus")]),
        ("Linux", "device · Hyprland, X11", [
            ("wlroots · libei", "XTest on X11"), ("data-control", "xclip on X11"),
            ("wlr-screencopy", "ximagesrc on X11"), ("GStreamer VA-API", "HEVC in · H.264 out"),
            ("PulseAudio sink", "Opus")]),
        ("Windows", "device · daemon", [
            ("SendInput", "replays input"), ("Win32 clipboard", "text · images"),
            ("DXGI capture", "d3d11screencapturesrc"), ("GStreamer D3D11", "NVENC · QSV · AMF · MF"),
            ("WASAPI loopback", "Opus")]),
    ]
    core = ["QUIC · quinn · rustls", "Input session", "Clipboard sync", "Adaptive bitrate", "Platform trait"]

    s = Svg(1000, 470, t)
    x0, cw = 196, 156
    for i, name in enumerate(cols):
        s.text(x0 + i * cw + cw / 2 - 4, 46, name, 12, t["muted"], 700, mono=True, anchor="middle")
    s.text(32, 46, "PER SYSTEM", 12, t["accent"], 700, mono=True)
    for r, (name, sub, cells) in enumerate(rows):
        y = 64 + r * 84
        s.box(20, y, 960, 72, t["card"], r=12)
        s.text(40, y + 32, name, 18, weight=700)
        s.text(40, y + 52, sub, 12, t["green"])
        for i, (main, small) in enumerate(cells):
            s.chip(x0 + i * cw, y + 11, cw - 8, main, small)
    y = 330
    s.parts.append(f'<line x1="500" y1="{y - 12}" x2="500" y2="{y + 6}" stroke="{t["accent"]}" '
                   f'stroke-width="2" stroke-dasharray="4 4"/>')
    s.box(20, y + 10, 960, 116, t["card"], t["accent"], r=14, width=2)
    s.text(40, y + 42, "Shared core", 18, weight=700)
    s.text(150, y + 42, "Rust · one crate · the same code on every system", 13, t["accent"])
    w = (960 - 40 - 4 * 8) / 5
    for i, name in enumerate(core):
        s.chip(40 + i * (w + 8), y + 62, w, name)
    s.save(f"stack-{theme}.svg")


if __name__ == "__main__":
    for theme in THEMES:
        desk(theme)
        arch(theme)
        stack(theme)
    print("wrote docs/images/{desk,arch,stack}-{dark,light}.svg")
