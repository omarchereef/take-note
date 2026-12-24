# Generates the illustration covers in assets/covers/ (pure Python, no dependencies).
# Each theme = <name>.svg (the drawing, 2:1, shown centred at the cover's height)
#            + <name>-bg.svg (a seamless decorative tile repeated behind it).
# Colours / names used by the app live in src/look.rs (ART_COVERS).
import os, random, math

OUT = os.path.join(os.path.dirname(__file__), '..', 'assets', 'covers')
NAVY, NAVY2, CORAL, CORAL2 = '#1E2A44', '#2E3D63', '#FF6F61', '#FF8A7A'
BLUE, BLUE2, SKY, YELLOW = '#3B7BF6', '#7FA9FF', '#BFD7FF', '#FFC94D'
MINT, MINT2, LAV, LAV2, WHITE, PINK = '#2FBF9B', '#8FE3CC', '#8B7CF6', '#C9C0FF', '#FFFFFF', '#FF9EC0'


def svg(w, h, body, extra=''):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}"{extra}>{body}</svg>\n'


def shadow(cx, cy, rx, ry=10, op=.12):
    return f'<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="{NAVY}" opacity="{op}"/>'


def sparkle(x, y, s, c, op=1):
    p = f'M{x} {y-s} C{x+s*.18} {y-s*.18} {x+s*.18} {y-s*.18} {x+s} {y} C{x+s*.18} {y+s*.18} {x+s*.18} {y+s*.18} {x} {y+s} C{x-s*.18} {y+s*.18} {x-s*.18} {y+s*.18} {x-s} {y} C{x-s*.18} {y-s*.18} {x-s*.18} {y-s*.18} {x} {y-s}Z'
    return f'<path d="{p}" fill="{c}" opacity="{op}"/>'


def heart(x, y, s, c, op=1):
    p = (f'M{x} {y+s*.9} C{x-s*1.4} {y-s*.1} {x-s*.9} {y-s*1.1} {x} {y-s*.35} '
         f'C{x+s*.9} {y-s*1.1} {x+s*1.4} {y-s*.1} {x} {y+s*.9}Z')
    return f'<path d="{p}" fill="{c}" opacity="{op}"/>'


def note_glyph(x, y, s, c, op=1):
    return (f'<g fill="{c}" opacity="{op}"><ellipse cx="{x}" cy="{y}" rx="{s*.55}" ry="{s*.42}" transform="rotate(-20 {x} {y})"/>'
            f'<rect x="{x+s*.4}" y="{y-s*1.6}" width="{s*.18}" height="{s*1.6}"/>'
            f'<path d="M{x+s*.4} {y-s*1.6} q{s*.7} {s*.2} {s*.8} {s*.8} q-{s*.3} -{s*.4} -{s*.8} -{s*.35}Z"/></g>')


# ---------------------------------------------------------------- tiles
def tile(seed, kinds, ink, ink2, n=14):
    rnd = random.Random(seed)
    out = []
    cells = int(math.ceil(math.sqrt(n)))
    step = 240 / cells
    i = 0
    for gy in range(cells):
        for gx in range(cells):
            if i >= n: break
            i += 1
            x = gx * step + rnd.uniform(18, step - 18)
            y = gy * step + rnd.uniform(18, step - 18)
            x, y = min(max(x, 16), 224), min(max(y, 16), 224)
            k = rnd.choice(kinds)
            c = ink if rnd.random() < .6 else ink2
            op = round(rnd.uniform(.35, .7), 2)
            s = rnd.uniform(4, 8)
            r = rnd.uniform(0, 360)
            if k == 'dot': out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{s*.55:.1f}" fill="{c}" opacity="{op}"/>')
            elif k == 'ring': out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{s*.8:.1f}" fill="none" stroke="{c}" stroke-width="2.2" opacity="{op}"/>')
            elif k == 'plus': out.append(f'<path d="M{x-s:.1f} {y:.1f}h{2*s:.1f}M{x:.1f} {y-s:.1f}v{2*s:.1f}" stroke="{c}" stroke-width="2.6" stroke-linecap="round" opacity="{op}"/>')
            elif k == 'cross': out.append(f'<path d="M{x-s*.7:.1f} {y-s*.7:.1f}l{1.4*s:.1f} {1.4*s:.1f}M{x+s*.7:.1f} {y-s*.7:.1f}l-{1.4*s:.1f} {1.4*s:.1f}" stroke="{c}" stroke-width="2.6" stroke-linecap="round" opacity="{op}"/>')
            elif k == 'tri': out.append(f'<path d="M{x:.1f} {y-s:.1f}L{x+s*.9:.1f} {y+s*.6:.1f}L{x-s*.9:.1f} {y+s*.6:.1f}Z" fill="none" stroke="{c}" stroke-width="2.2" stroke-linejoin="round" opacity="{op}" transform="rotate({r:.0f} {x:.1f} {y:.1f})"/>')
            elif k == 'square': out.append(f'<rect x="{x-s*.7:.1f}" y="{y-s*.7:.1f}" width="{s*1.4:.1f}" height="{s*1.4:.1f}" rx="2" fill="none" stroke="{c}" stroke-width="2.2" opacity="{op}" transform="rotate({r:.0f} {x:.1f} {y:.1f})"/>')
            elif k == 'sparkle': out.append(sparkle(round(x, 1), round(y, 1), round(s * 1.2, 1), c, op))
            elif k == 'heart': out.append(heart(round(x, 1), round(y, 1), round(s * .9, 1), c, op))
            elif k == 'note': out.append(note_glyph(round(x, 1), round(y + s, 1), round(s * 1.1, 1), c, op))
            elif k == 'wave': out.append(f'<path d="M{x-s*1.4:.1f} {y:.1f}q{s*.35:.1f} -{s*.6:.1f} {s*.7:.1f} 0t{s*.7:.1f} 0t{s*.7:.1f} 0t{s*.7:.1f} 0" fill="none" stroke="{c}" stroke-width="2.2" stroke-linecap="round" opacity="{op}"/>')
            elif k == 'star': out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{s*.25:.1f}" fill="{c}" opacity="{op}"/>')
            elif k == 'cloud': out.append(f'<path d="M{x-s*2:.1f} {y+s*.5:.1f}a{s*.8:.1f} {s*.8:.1f} 0 0 1 {s*.6:.1f} -{s*1.3:.1f}a{s*1.1:.1f} {s*1.1:.1f} 0 0 1 {s*2:.1f} -{s*.2:.1f}a{s*.8:.1f} {s*.8:.1f} 0 0 1 {s*1.4:.1f} {s*1.5:.1f}Z" fill="{c}" opacity="{op*.7:.2f}"/>')
            elif k == 'coin': out.append(f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{s*.8:.1f}" fill="none" stroke="{c}" stroke-width="2.2" opacity="{op}"/><circle cx="{x:.1f}" cy="{y:.1f}" r="{s*.25:.1f}" fill="{c}" opacity="{op}"/>')
            elif k == 'leaf': out.append(f'<path d="M{x:.1f} {y+s:.1f}C{x-s:.1f} {y:.1f} {x-s*.4:.1f} {y-s:.1f} {x+s*.8:.1f} {y-s*1.2:.1f}C{x+s*.9:.1f} {y:.1f} {x+s*.4:.1f} {y+s*.8:.1f} {x:.1f} {y+s:.1f}Z" fill="{c}" opacity="{op}" transform="rotate({r:.0f} {x:.1f} {y:.1f})"/>')
            elif k == 'bracket': out.append(f'<path d="M{x-s*.2:.1f} {y-s:.1f}L{x-s:.1f} {y:.1f}L{x-s*.2:.1f} {y+s:.1f}M{x+s*.2:.1f} {y-s:.1f}L{x+s:.1f} {y:.1f}L{x+s*.2:.1f} {y+s:.1f}" fill="none" stroke="{c}" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" opacity="{op}"/>')
            elif k == 'check': out.append(f'<path d="M{x-s*.8:.1f} {y:.1f}l{s*.6:.1f} {s*.6:.1f}l{s:.1f} -{s*1.1:.1f}" fill="none" stroke="{c}" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" opacity="{op}"/>')
    return svg(240, 240, ''.join(out))


# ---------------------------------------------------------------- drawings (480 x 240)
def work():
    return svg(480, 240, ''.join([
        shadow(240, 214, 170, 12),
        # plant
        f'<path d="M92 214h40l6-56h-52z" fill="{CORAL}"/><rect x="82" y="150" width="60" height="12" rx="4" fill="{CORAL2}"/>',
        f'<path d="M112 150C96 120 80 116 70 98c22 0 36 18 42 52z" fill="{MINT}"/><path d="M112 150c4-34 18-52 40-58-4 22-20 40-40 58z" fill="{MINT2}"/><path d="M112 150c-2-30 0-50 10-74 10 24 4 50-10 74z" fill="{MINT}"/>',
        # laptop
        f'<rect x="166" y="62" width="168" height="112" rx="10" fill="{NAVY}"/><rect x="176" y="72" width="148" height="92" rx="4" fill="{SKY}"/>',
        f'<rect x="188" y="86" width="60" height="9" rx="4.5" fill="{BLUE}"/><rect x="188" y="104" width="112" height="7" rx="3.5" fill="{WHITE}"/><rect x="188" y="118" width="94" height="7" rx="3.5" fill="{WHITE}"/><rect x="188" y="132" width="104" height="7" rx="3.5" fill="{WHITE}"/><rect x="188" y="146" width="56" height="7" rx="3.5" fill="{WHITE}"/>',
        f'<path d="M146 178h208l-10 22H156z" fill="{NAVY2}"/><rect x="226" y="178" width="48" height="6" rx="3" fill="{NAVY}"/>',
        # mug
        f'<path d="M362 150h46v42a12 12 0 0 1-12 12h-22a12 12 0 0 1-12-12z" fill="{BLUE}"/><path d="M408 162h6a12 12 0 0 1 0 24h-6" fill="none" stroke="{BLUE}" stroke-width="7"/>',
        f'<path d="M376 138c-6-8 6-12 0-22M392 138c-6-8 6-12 0-22" fill="none" stroke="{NAVY}" stroke-opacity=".35" stroke-width="4" stroke-linecap="round"/>',
        # sticky note
        f'<g transform="rotate(8 380 70)"><rect x="352" y="44" width="56" height="56" rx="4" fill="{YELLOW}"/><rect x="362" y="60" width="34" height="5" rx="2.5" fill="{NAVY}" opacity=".35"/><rect x="362" y="72" width="26" height="5" rx="2.5" fill="{NAVY}" opacity=".35"/></g>',
    ]))


def content():
    return svg(480, 240, ''.join([
        shadow(240, 218, 150, 11),
        # ring light
        f'<circle cx="150" cy="104" r="62" fill="none" stroke="{WHITE}" stroke-width="16"/><circle cx="150" cy="104" r="62" fill="none" stroke="{YELLOW}" stroke-width="4" stroke-dasharray="4 10" opacity=".7"/>',
        f'<rect x="146" y="166" width="8" height="46" fill="{NAVY2}"/><path d="M128 214l22-14 22 14" fill="none" stroke="{NAVY2}" stroke-width="6" stroke-linecap="round"/>',
        # phone
        f'<rect x="212" y="34" width="96" height="176" rx="16" fill="{NAVY}"/><rect x="220" y="44" width="80" height="156" rx="10" fill="{CORAL}"/>',
        f'<circle cx="260" cy="112" r="22" fill="{WHITE}" opacity=".95"/><path d="M253 100v24l20-12z" fill="{CORAL}"/>',
        f'<rect x="230" y="166" width="44" height="6" rx="3" fill="{WHITE}" opacity=".85"/><rect x="230" y="178" width="30" height="6" rx="3" fill="{WHITE}" opacity=".6"/><rect x="246" y="48" width="28" height="5" rx="2.5" fill="{NAVY}"/>',
        # reactions
        f'<rect x="322" y="54" width="70" height="34" rx="17" fill="{WHITE}"/>' + heart(342, 71, 9, PINK) + f'<rect x="356" y="66" width="24" height="9" rx="4.5" fill="{PINK}" opacity=".6"/>',
        f'<rect x="330" y="104" width="62" height="34" rx="17" fill="{WHITE}"/><path d="M344 128v-12h5v12zM352 128v-12l6-10c4 0 5 3 4 6l-1 4h8c3 0 4 2 3 5l-3 7z" fill="{BLUE}"/>',
        # mic
        f'<rect x="346" y="150" width="26" height="40" rx="13" fill="{LAV}"/><path d="M338 172a21 21 0 0 0 42 0" fill="none" stroke="{NAVY2}" stroke-width="5"/><rect x="356" y="192" width="6" height="18" fill="{NAVY2}"/>',
        sparkle(402, 40, 9, YELLOW), sparkle(96, 54, 7, WHITE),
    ]))


def games():
    pad = 'M150 92c18-14 52-16 90-16s72 2 90 16c18 14 34 64 34 92 0 22-18 32-34 26-18-6-26-34-48-34h-84c-22 0-30 28-48 34-16 6-34-4-34-26 0-28 16-78 34-92z'
    return svg(480, 240, ''.join([
        shadow(240, 222, 160, 11),
        f'<path d="{pad}" fill="{NAVY}"/><path d="{pad}" fill="{NAVY2}" transform="translate(0 -6)"/>',
        # d-pad
        f'<rect x="164" y="114" width="18" height="54" rx="4" fill="{SKY}"/><rect x="146" y="132" width="54" height="18" rx="4" fill="{SKY}"/>',
        # buttons
        f'<circle cx="312" cy="114" r="10" fill="{MINT}"/><circle cx="334" cy="136" r="10" fill="{CORAL}"/><circle cx="290" cy="136" r="10" fill="{BLUE2}"/><circle cx="312" cy="158" r="10" fill="{YELLOW}"/>',
        f'<rect x="222" y="112" width="18" height="8" rx="4" fill="{SKY}" opacity=".7"/><rect x="246" y="112" width="18" height="8" rx="4" fill="{SKY}" opacity=".7"/>',
        f'<circle cx="214" cy="164" r="16" fill="{NAVY}"/><circle cx="270" cy="164" r="16" fill="{NAVY}"/><circle cx="214" cy="164" r="9" fill="{LAV}"/><circle cx="270" cy="164" r="9" fill="{LAV}"/>',
        # pixel hearts / coin
        ''.join(f'<rect x="{88 + x * 6}" y="{48 + y * 6}" width="6" height="6" fill="{CORAL}"/>' for y, row in enumerate(['0110110', '1111111', '1111111', '0111110', '0011100', '0001000']) for x, ch in enumerate(row) if ch == '1'),
        f'<circle cx="400" cy="62" r="18" fill="{YELLOW}"/><circle cx="400" cy="62" r="11" fill="none" stroke="#E0A800" stroke-width="3"/>',
        sparkle(370, 30, 7, WHITE), sparkle(140, 40, 6, WHITE),
    ]))


def todo():
    rows = ''
    for i, done in enumerate([True, True, False]):
        y = 92 + i * 36
        box = (f'<rect x="196" y="{y}" width="22" height="22" rx="6" fill="{MINT}"/><path d="M201 {y+11}l5 5 8-10" fill="none" stroke="{WHITE}" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/>'
               if done else f'<rect x="197.5" y="{y+1.5}" width="19" height="19" rx="5" fill="none" stroke="{NAVY2}" stroke-width="3"/>')
        rows += box + f'<rect x="228" y="{y+7}" width="{[70, 52, 62][i]}" height="8" rx="4" fill="{NAVY}" opacity="{.25 if done else .55}"/>'
    return svg(480, 240, ''.join([
        shadow(240, 222, 130, 11),
        f'<rect x="176" y="40" width="148" height="182" rx="14" fill="{NAVY}"/><rect x="184" y="56" width="132" height="158" rx="8" fill="{WHITE}"/>',
        f'<rect x="216" y="30" width="68" height="26" rx="8" fill="{CORAL}"/><circle cx="250" cy="36" r="5" fill="{NAVY}"/>',
        f'<rect x="196" y="70" width="60" height="9" rx="4.5" fill="{BLUE}"/>', rows,
        # pencil
        f'<g transform="rotate(35 352 120)"><rect x="342" y="62" width="20" height="104" rx="3" fill="{YELLOW}"/><rect x="342" y="62" width="20" height="16" rx="3" fill="{PINK}"/><rect x="342" y="76" width="20" height="6" fill="#C9CED8"/><path d="M342 166h20l-10 20z" fill="#F4D9B0"/><path d="M349 180h6l-3 6z" fill="{NAVY}"/></g>',
        # calendar chip
        f'<rect x="96" y="96" width="56" height="58" rx="10" fill="{WHITE}"/><rect x="96" y="96" width="56" height="18" rx="10" fill="{CORAL}"/><rect x="96" y="106" width="56" height="8" fill="{CORAL}"/><rect x="108" y="124" width="10" height="9" rx="2" fill="{BLUE2}"/><rect x="122" y="124" width="10" height="9" rx="2" fill="{BLUE2}"/><rect x="136" y="124" width="10" height="9" rx="2" fill="{BLUE2}" opacity=".5"/><rect x="108" y="138" width="10" height="9" rx="2" fill="{BLUE2}" opacity=".5"/><rect x="122" y="138" width="10" height="9" rx="2" fill="{CORAL}"/>',
        sparkle(372, 54, 8, WHITE), sparkle(120, 66, 6, YELLOW),
    ]))


def ideas():
    rays = ''.join(f'<rect x="236" y="6" width="8" height="22" rx="4" fill="{YELLOW}" transform="rotate({a} 240 96)"/>' for a in (-70, -40, 0, 40, 70))
    return svg(480, 240, ''.join([
        shadow(240, 222, 90, 10),
        rays,
        f'<path d="M240 40a58 58 0 0 1 34 105c-8 6-12 14-12 22v8h-44v-8c0-8-4-16-12-22a58 58 0 0 1 34-105z" fill="{YELLOW}"/>',
        f'<path d="M222 82a24 24 0 0 1 18-14" fill="none" stroke="{WHITE}" stroke-width="7" stroke-linecap="round" opacity=".8"/>',
        f'<path d="M228 176v-30l12 10 12-10v30" fill="none" stroke="#E0A800" stroke-width="4" stroke-linejoin="round"/>',
        f'<rect x="216" y="176" width="48" height="12" rx="5" fill="{NAVY2}"/><rect x="220" y="190" width="40" height="12" rx="5" fill="{NAVY}"/><rect x="228" y="204" width="24" height="9" rx="4.5" fill="{NAVY2}"/>',
        # side notes
        f'<g transform="rotate(-8 120 120)"><rect x="88" y="92" width="64" height="64" rx="6" fill="{WHITE}"/><rect x="100" y="108" width="40" height="6" rx="3" fill="{LAV}"/><rect x="100" y="122" width="30" height="6" rx="3" fill="{LAV2}"/><rect x="100" y="136" width="36" height="6" rx="3" fill="{LAV2}"/></g>',
        f'<g transform="rotate(7 360 130)"><rect x="328" y="100" width="64" height="64" rx="6" fill="{CORAL}"/><path d="M344 132l10 10 22-22" fill="none" stroke="{WHITE}" stroke-width="6" stroke-linecap="round" stroke-linejoin="round"/></g>',
        sparkle(330, 50, 10, WHITE), sparkle(150, 60, 8, WHITE), sparkle(400, 80, 6, YELLOW),
    ]))


def study():
    return svg(480, 240, ''.join([
        shadow(240, 216, 150, 11),
        f'<rect x="150" y="174" width="190" height="34" rx="6" fill="{BLUE}"/><rect x="330" y="178" width="8" height="26" fill="{WHITE}" opacity=".7"/><rect x="166" y="186" width="70" height="8" rx="4" fill="{WHITE}" opacity=".5"/>',
        f'<rect x="164" y="142" width="170" height="32" rx="6" fill="{CORAL}"/><rect x="170" y="146" width="8" height="24" fill="{WHITE}" opacity=".6"/><rect x="250" y="154" width="64" height="8" rx="4" fill="{WHITE}" opacity=".5"/>',
        f'<rect x="156" y="112" width="160" height="30" rx="6" fill="{MINT}"/><rect x="304" y="116" width="8" height="22" fill="{WHITE}" opacity=".7"/><rect x="172" y="122" width="56" height="8" rx="4" fill="{WHITE}" opacity=".5"/>',
        # cap
        f'<path d="M236 108l-46-10 0-22h92v22z" fill="{NAVY2}"/><path d="M236 50l78 26-78 26-78-26z" fill="{NAVY}"/>',
        f'<path d="M300 80v34" stroke="{YELLOW}" stroke-width="4"/><circle cx="300" cy="118" r="7" fill="{YELLOW}"/>',
        # apple
        f'<path d="M372 210c-22 0-30-26-24-42 6-14 18-16 26-10 8-6 20-4 26 10 6 16-2 42-24 42z" fill="{CORAL}"/><path d="M374 158c0-10 4-16 12-20" fill="none" stroke="{NAVY2}" stroke-width="4" stroke-linecap="round"/><path d="M380 150c8-10 18-8 22-6-6 8-14 10-22 6z" fill="{MINT}"/>',
        # pencil cup
        f'<rect x="96" y="150" width="40" height="58" rx="6" fill="{LAV}"/><rect x="104" y="114" width="7" height="40" rx="3" fill="{YELLOW}"/><rect x="114" y="104" width="7" height="50" rx="3" fill="{BLUE2}"/><rect x="124" y="120" width="7" height="34" rx="3" fill="{MINT}"/>',
        sparkle(372, 60, 8, WHITE), sparkle(120, 70, 7, YELLOW),
    ]))


def music():
    return svg(480, 240, ''.join([
        shadow(240, 220, 120, 10),
        f'<path d="M168 150a72 72 0 0 1 144 0" fill="none" stroke="{NAVY}" stroke-width="16" stroke-linecap="round"/>',
        f'<rect x="150" y="136" width="42" height="72" rx="18" fill="{CORAL}"/><rect x="288" y="136" width="42" height="72" rx="18" fill="{CORAL}"/>',
        f'<rect x="170" y="146" width="14" height="52" rx="7" fill="{NAVY}"/><rect x="296" y="146" width="14" height="52" rx="7" fill="{NAVY}"/>',
        note_glyph(380, 120, 22, BLUE), note_glyph(110, 104, 18, LAV), note_glyph(404, 186, 14, MINT),
        # equaliser
        ''.join(f'<rect x="{206 + i * 14}" y="{196 - hh}" width="9" height="{hh}" rx="4.5" fill="{c}"/>' for i, (hh, c) in enumerate([(30, BLUE), (52, MINT), (40, YELLOW), (60, LAV), (34, BLUE)])),
        sparkle(342, 50, 9, WHITE), sparkle(140, 46, 7, YELLOW),
    ]))


def travel():
    return svg(480, 240, ''.join([
        f'<path d="M60 210l70-86 44 50 40-34 70 70z" fill="{BLUE2}"/><path d="M130 124l18 22-14 8-12-14z" fill="{WHITE}"/>',
        f'<path d="M200 210l86-104 86 104z" fill="{BLUE}"/><path d="M286 106l24 29-14 6-10-12-12 10-12-4z" fill="{WHITE}"/>',
        f'<rect x="50" y="208" width="380" height="8" rx="4" fill="{NAVY}" opacity=".15"/>',
        # pin
        f'<path d="M390 150c-20-24-34-40-34-58a34 34 0 0 1 68 0c0 18-14 34-34 58z" fill="{CORAL}"/><circle cx="390" cy="92" r="13" fill="{WHITE}"/>',
        shadow(390, 156, 14, 4, .2),
        # plane + trail
        f'<path d="M96 96c40-50 110-54 160-40" fill="none" stroke="{WHITE}" stroke-width="4" stroke-dasharray="2 12" stroke-linecap="round"/>',
        f'<g transform="rotate(14 290 62)"><path d="M250 62l84-26-30 56-16-18z" fill="{WHITE}"/><path d="M288 74l46-38-30 56z" fill="#DDE6F7"/><path d="M288 74l0 22 12-14z" fill="#C3CFE8"/></g>',
        # sun
        f'<circle cx="160" cy="56" r="20" fill="{YELLOW}"/>',
        sparkle(430, 40, 7, WHITE),
    ]))


def design():
    blob = 'M240 52c58-6 108 30 112 78 3 34-26 44-46 40-18-4-30 6-26 22 4 18-14 30-40 28-58-4-104-40-104-86 0-46 46-78 104-82z'
    return svg(480, 240, ''.join([
        shadow(240, 214, 130, 11),
        f'<path d="{blob}" fill="{WHITE}"/>',
        f'<circle cx="190" cy="104" r="16" fill="{CORAL}"/><circle cx="234" cy="82" r="16" fill="{YELLOW}"/><circle cx="284" cy="88" r="16" fill="{MINT}"/><circle cx="316" cy="122" r="15" fill="{BLUE}"/><circle cx="196" cy="152" r="15" fill="{LAV}"/>',
        # brush
        f'<g transform="rotate(-38 352 150)"><rect x="344" y="96" width="16" height="92" rx="8" fill="{NAVY}"/><rect x="342" y="84" width="20" height="16" rx="3" fill="#C9CED8"/><path d="M342 84c0-18 6-30 10-38 4 8 10 20 10 38z" fill="{CORAL}"/></g>',
        # bezier
        f'<path d="M80 176c30-60 70-60 100-30" fill="none" stroke="{NAVY}" stroke-width="4"/><path d="M80 176l20-56M180 146l-10-50" stroke="{NAVY}" stroke-opacity=".4" stroke-width="2.5"/>',
        f'<rect x="74" y="170" width="12" height="12" rx="2" fill="{WHITE}" stroke="{NAVY}" stroke-width="3"/><rect x="174" y="140" width="12" height="12" rx="2" fill="{WHITE}" stroke="{NAVY}" stroke-width="3"/><circle cx="100" cy="120" r="5" fill="{BLUE}"/><circle cx="170" cy="96" r="5" fill="{BLUE}"/>',
        # shapes
        f'<rect x="388" y="60" width="34" height="34" rx="6" fill="{LAV}" transform="rotate(12 405 77)"/><path d="M410 140l22 38h-44z" fill="{YELLOW}"/>',
        sparkle(120, 52, 8, WHITE),
    ]))


def code():
    return svg(480, 240, ''.join([
        shadow(240, 220, 160, 11),
        f'<rect x="110" y="40" width="260" height="168" rx="14" fill="{NAVY}"/><rect x="110" y="40" width="260" height="30" rx="14" fill="{NAVY2}"/><rect x="110" y="56" width="260" height="14" fill="{NAVY2}"/>',
        f'<circle cx="130" cy="55" r="5" fill="{CORAL}"/><circle cx="146" cy="55" r="5" fill="{YELLOW}"/><circle cx="162" cy="55" r="5" fill="{MINT}"/>',
        f'<path d="M156 116l-22 18 22 18M200 152l22-18-22-18" fill="none" stroke="{MINT}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/><path d="M188 108l-20 52" stroke="{CORAL}" stroke-width="7" stroke-linecap="round"/>',
        f'<rect x="244" y="92" width="56" height="8" rx="4" fill="{LAV}"/><rect x="306" y="92" width="38" height="8" rx="4" fill="{BLUE2}"/>',
        f'<rect x="256" y="112" width="44" height="8" rx="4" fill="{YELLOW}"/><rect x="306" y="112" width="26" height="8" rx="4" fill="{WHITE}" opacity=".5"/>',
        f'<rect x="256" y="132" width="70" height="8" rx="4" fill="{MINT}"/><rect x="256" y="152" width="36" height="8" rx="4" fill="{BLUE2}"/><rect x="244" y="172" width="22" height="8" rx="4" fill="{LAV}"/>',
        f'<rect x="300" y="152" width="4" height="12" fill="{WHITE}"/>',
        # gear
        f'<g transform="translate(398 160)"><circle r="20" fill="{CORAL}"/>' + ''.join(f'<rect x="-6" y="-30" width="12" height="14" rx="3" fill="{CORAL}" transform="rotate({a})"/>' for a in range(0, 360, 45)) + f'<circle r="8" fill="{WHITE}"/></g>',
        sparkle(84, 70, 8, WHITE), sparkle(406, 56, 7, YELLOW),
    ]))


def calm():
    return svg(480, 240, ''.join([
        f'<circle cx="240" cy="104" r="64" fill="{YELLOW}" opacity=".25"/><circle cx="240" cy="104" r="46" fill="{YELLOW}"/>',
        f'<path d="M70 206c0-30 40-58 120-58 50 0 70 18 100 18 40 0 60-22 100-22 34 0 52 24 52 62z" fill="{MINT2}"/>',
        f'<path d="M96 212c10-22 60-34 120-30 40 2 60 12 100 10 34-2 60-4 74 20z" fill="{MINT}"/>',
        shadow(260, 214, 180, 8, .1),
        # trees
        f'<path d="M142 168l14-40 14 40z" fill="{NAVY2}"/><rect x="154" y="166" width="4" height="10" fill="{NAVY2}"/><path d="M166 172l10-30 10 30z" fill="{NAVY}"/>',
        f'<path d="M342 170l16-46 16 46z" fill="{NAVY2}"/><rect x="356" y="168" width="4" height="10" fill="{NAVY2}"/>',
        # birds + clouds
        f'<path d="M318 70q8-8 14 0q6-8 14 0M290 52q6-6 10 0q5-6 10 0" fill="none" stroke="{NAVY}" stroke-width="3" stroke-linecap="round" opacity=".6"/>',
        f'<path d="M90 92a16 16 0 0 1 28-14 20 20 0 0 1 36 6 12 12 0 0 1 0 24H96a10 10 0 0 1-6-16z" fill="{WHITE}"/>',
        f'<path d="M352 120a12 12 0 0 1 22-10 15 15 0 0 1 27 5 9 9 0 0 1 0 18h-44a8 8 0 0 1-5-13z" fill="{WHITE}" opacity=".9"/>',
    ]))


def night():
    return svg(480, 240, ''.join([
        f'<circle cx="236" cy="118" r="62" fill="{YELLOW}"/><circle cx="270" cy="98" r="54" fill="{NAVY}"/>',
        f'<circle cx="198" cy="118" r="8" fill="#E0A800" opacity=".45"/><circle cx="214" cy="156" r="6" fill="#E0A800" opacity=".45"/><circle cx="190" cy="146" r="4" fill="#E0A800" opacity=".45"/>',
        # planet
        f'<circle cx="376" cy="150" r="26" fill="{LAV}"/><ellipse cx="376" cy="150" rx="46" ry="12" fill="none" stroke="{LAV2}" stroke-width="5" transform="rotate(-18 376 150)"/>',
        f'<path d="M352 148a26 26 0 0 1 48 0" fill="{LAV}"/>',
        sparkle(130, 70, 12, WHITE), sparkle(330, 58, 9, WHITE), sparkle(110, 160, 7, YELLOW), sparkle(420, 80, 6, WHITE),
        f'<circle cx="160" cy="120" r="3" fill="{WHITE}"/><circle cx="300" cy="196" r="3" fill="{WHITE}"/><circle cx="70" cy="110" r="2.5" fill="{WHITE}"/><circle cx="420" cy="200" r="2.5" fill="{WHITE}"/>',
    ]))


def food():
    return svg(480, 240, ''.join([
        shadow(240, 214, 160, 11),
        # cup
        f'<ellipse cx="190" cy="200" rx="70" ry="12" fill="{WHITE}"/>',
        f'<path d="M140 110h100l-10 80a14 14 0 0 1-14 12h-52a14 14 0 0 1-14-12z" fill="{CORAL}"/><path d="M238 126h10a20 20 0 0 1 0 40h-14" fill="none" stroke="{CORAL}" stroke-width="10"/>',
        f'<ellipse cx="190" cy="110" rx="50" ry="10" fill="#8A5A3C"/><path d="M178 108c6-6 18-6 24 0-6 4-18 4-24 0z" fill="#E8C9A8"/>',
        f'<path d="M172 90c-8-10 8-16 0-30M196 90c-8-10 8-16 0-30" fill="none" stroke="{NAVY}" stroke-opacity=".3" stroke-width="5" stroke-linecap="round"/>',
        # croissant
        f'<path d="M282 190c-6-30 18-62 58-64s66 28 62 58c-14-8-22-10-30-8 2-8-6-14-12-10-6-6-18-6-22 2-8-4-16 2-14 10-12-2-24 2-42 12z" fill="{YELLOW}"/>',
        f'<path d="M318 144c6 14 6 26 2 40M346 132c4 16 4 32 0 48M374 142c-2 14-2 24 2 38" fill="none" stroke="#E0A800" stroke-width="4" stroke-linecap="round"/>',
        # spoon + leaf
        f'<rect x="96" y="150" width="8" height="54" rx="4" fill="#C9CED8" transform="rotate(-20 100 176)"/><ellipse cx="108" cy="146" rx="10" ry="14" fill="#C9CED8" transform="rotate(-20 108 146)"/>',
        sparkle(392, 60, 8, WHITE), sparkle(120, 66, 7, WHITE),
    ]))


def finance():
    coins = ''.join(f'<ellipse cx="150" cy="{196 - i * 13}" rx="34" ry="11" fill="{YELLOW if i % 2 else "#F2B630"}"/>' for i in range(7))
    coins2 = ''.join(f'<ellipse cx="208" cy="{200 - i * 13}" rx="30" ry="10" fill="{YELLOW if i % 2 else "#F2B630"}"/>' for i in range(4))
    return svg(480, 240, ''.join([
        shadow(260, 214, 170, 11),
        coins, f'<ellipse cx="150" cy="118" rx="34" ry="11" fill="{YELLOW}"/><ellipse cx="150" cy="118" rx="22" ry="6" fill="none" stroke="#E0A800" stroke-width="3"/>',
        coins2,
        # chart
        f'<rect x="262" y="60" width="150" height="148" rx="12" fill="{WHITE}"/>',
        ''.join(f'<rect x="{278 + i * 32}" y="{194 - hh}" width="20" height="{hh}" rx="4" fill="{c}"/>' for i, (hh, c) in enumerate([(36, SKY), (58, BLUE2), (48, SKY), (92, BLUE)])),
        f'<path d="M282 150l30-22 30 10 46-50" fill="none" stroke="{CORAL}" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/><path d="M372 82l18-4-4 18" fill="none" stroke="{CORAL}" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>',
        sparkle(110, 70, 8, WHITE), sparkle(436, 50, 7, YELLOW),
    ]))


def film():
    holes = ''.join(f'<rect x="{126 + i * 26}" y="{y}" width="12" height="8" rx="2" fill="{WHITE}" opacity=".85"/>' for i in range(9) for y in (150, 196))
    return svg(480, 240, ''.join([
        shadow(240, 220, 160, 11),
        f'<g transform="rotate(-4 240 180)"><rect x="112" y="142" width="244" height="68" rx="6" fill="{NAVY}"/>{holes}'
        f'<rect x="124" y="162" width="66" height="28" rx="3" fill="{CORAL}"/><rect x="200" y="162" width="66" height="28" rx="3" fill="{BLUE2}"/><rect x="276" y="162" width="66" height="28" rx="3" fill="{MINT}"/></g>',
        # clapperboard
        f'<rect x="178" y="66" width="124" height="78" rx="8" fill="{NAVY2}"/><rect x="190" y="88" width="64" height="7" rx="3.5" fill="{WHITE}" opacity=".6"/><rect x="190" y="104" width="44" height="7" rx="3.5" fill="{WHITE}" opacity=".4"/><rect x="190" y="120" width="54" height="7" rx="3.5" fill="{WHITE}" opacity=".4"/>',
        f'<g transform="rotate(-14 178 62)"><rect x="178" y="44" width="124" height="20" rx="4" fill="{WHITE}"/>' + ''.join(f'<path d="M{186 + i * 26} 44h12l-12 20h-12z" fill="{NAVY}"/>' for i in range(5)) + '</g>',
        # play + star
        f'<circle cx="382" cy="86" r="26" fill="{CORAL}"/><path d="M374 72v28l22-14z" fill="{WHITE}"/>',
        sparkle(110, 80, 10, YELLOW), sparkle(420, 140, 7, WHITE),
    ]))


THEMES = {
    # name: (drawing, tile kinds, tile ink, tile ink 2)
    'work':    (work,    ['dot', 'plus', 'ring'],          '#5B7BB5', '#F28C7E'),
    'content': (content, ['heart', 'sparkle', 'dot'],      '#E46C8C', '#FFB347'),
    'games':   (games,   ['tri', 'ring', 'cross', 'square'], '#6E62D9', '#3BAE8C'),
    'todo':    (todo,    ['check', 'dot', 'ring'],         '#2E9C7E', '#5B7BB5'),
    'ideas':   (ideas,   ['sparkle', 'dot', 'plus'],       '#E0A800', '#8B7CF6'),
    'study':   (study,   ['plus', 'dot', 'tri'],           '#3B7BF6', '#F28C7E'),
    'music':   (music,   ['note', 'dot', 'wave'],          '#8B7CF6', '#E46C8C'),
    'travel':  (travel,  ['cloud', 'dot'],                 '#FFFFFF', '#FFFFFF'),
    'design':  (design,  ['ring', 'square', 'tri', 'dot'], '#E46C8C', '#3B7BF6'),
    'code':    (code,    ['bracket', 'dot', 'plus'],       '#5B7BB5', '#2E9C7E'),
    'calm':    (calm,    ['cloud', 'dot'],                 '#FFFFFF', '#FFFFFF'),
    'night':   (night,   ['star', 'sparkle', 'star'],      '#FFFFFF', '#FFD66B'),
    'food':    (food,    ['dot', 'leaf', 'ring'],          '#D9893B', '#3BAE8C'),
    'finance': (finance, ['coin', 'plus', 'dot'],          '#D9A400', '#3B7BF6'),
    'film':    (film,    ['dot', 'tri', 'square'],         '#5B7BB5', '#F28C7E'),
}

if __name__ == '__main__':
    os.makedirs(OUT, exist_ok=True)
    for i, (name, (fn, kinds, ink, ink2)) in enumerate(THEMES.items()):
        with open(os.path.join(OUT, f'{name}.svg'), 'w', encoding='utf-8') as f: f.write(fn())
        with open(os.path.join(OUT, f'{name}-bg.svg'), 'w', encoding='utf-8') as f: f.write(tile(i * 7 + 3, kinds, ink, ink2, 16 if name == 'night' else 12))
    print('wrote', len(THEMES) * 2, 'files to', os.path.normpath(OUT))
