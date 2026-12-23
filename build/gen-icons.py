# Generates all TakeNote icons (app + .tnote/.txt file icons). Requires rsvg-convert + ImageMagick.
import subprocess, os
D = '''<defs>
<linearGradient id="g2" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#E9EEFF"/></linearGradient>
<linearGradient id="coral" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#FF8A65"/><stop offset="1" stop-color="#FF4F7B"/></linearGradient>
<linearGradient id="navy" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#26307A"/><stop offset="1" stop-color="#121842"/></linearGradient>
<filter id="sh" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="0" dy="6" stdDeviation="7" flood-color="#0B0F4A" flood-opacity=".35"/></filter>
</defs>'''
svg = lambda b: f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">{D}{b}</svg>'
def cards(shadow=True, lines=True):
    f = ' filter="url(#sh)"' if shadow else ''
    l1 = '<rect x="54" y="84" width="60" height="14" rx="7" fill="#3D6BFF"/><rect x="54" y="112" width="78" height="12" rx="6" fill="#B9C4F5"/><rect x="54" y="136" width="50" height="12" rx="6" fill="#B9C4F5"/>' if lines else ''
    l2 = '<rect x="144" y="88" width="60" height="14" rx="7" fill="#fff"/><rect x="126" y="116" width="78" height="12" rx="6" fill="#fff" opacity=".75"/><rect x="154" y="140" width="50" height="12" rx="6" fill="#fff" opacity=".75"/>' if lines else ''
    return (f'<g transform="rotate(-8 100 130)"><rect x="34" y="52" width="118" height="152" rx="22" fill="url(#g2)"{f}/>{l1}</g>'
            f'<g transform="rotate(8 160 130)"><rect x="106" y="56" width="118" height="152" rx="22" fill="url(#coral)"{f}/>{l2}</g>')
APP = svg('<rect x="2" y="2" width="252" height="252" rx="60" fill="url(#navy)"/>' + cards())
# small sizes: full-bleed tile, cards scaled up, thicker simplified lines
APP_SMALL = svg('<rect x="0" y="0" width="256" height="256" rx="54" fill="url(#navy)"/><g transform="translate(128 130) scale(1.17) translate(-129 -130)">' + cards(False) + '</g>')
PAGE = 'M54 10h108l64 64v156a18 18 0 0 1-18 18H54a18 18 0 0 1-18-18V28a18 18 0 0 1 18-18z'
FOLD = 'M162 10l64 64h-46a18 18 0 0 1-18-18z'
lab = lambda t, s: f'<text x="131" y="222" text-anchor="middle" font-family="DejaVu Sans" font-weight="bold" font-size="{s}" fill="#fff">{t}</text>'
BEHIND = '<g transform="rotate(8 150 140)"><path d="M70 22h100l56 56v140a16 16 0 0 1-16 16H70a16 16 0 0 1-16-16V38a16 16 0 0 1 16-16z" fill="url(#coral)"/></g>'
def front(tx, lines, band, text, size):
    return (f'<g transform="{tx}"><path d="{PAGE}" fill="#fff" stroke="#C9CFDB" stroke-width="5"/><path d="{FOLD}" fill="#E8ECF4" stroke="#C9CFDB" stroke-width="5" stroke-linejoin="round"/>'
            f'{lines}<path d="M38 170h186v58a18 18 0 0 1-18 18H56a18 18 0 0 1-18-18z" fill="{band}"/>{lab(text, size)}</g>')
TN = svg(BEHIND + front('translate(-14 4) scale(.96)', '<rect x="62" y="70" width="70" height="13" rx="6.5" fill="#3D6BFF"/><rect x="62" y="96" width="112" height="12" rx="6" fill="#B7BFD0"/><rect x="62" y="120" width="84" height="12" rx="6" fill="#B7BFD0"/>', 'url(#navy)', 'TNOTE', 36))
TX = svg(front('translate(0 0)', '<rect x="62" y="70" width="70" height="12" rx="6" fill="#9AA3B5"/><rect x="62" y="96" width="112" height="12" rx="6" fill="#9AA3B5"/><rect x="62" y="120" width="84" height="12" rx="6" fill="#9AA3B5"/>', '#6B7891', 'TXT', 40))
here = os.path.dirname(os.path.abspath(__file__)); root = os.path.dirname(here)
tmp = '/tmp/tn-icons'; os.makedirs(tmp, exist_ok=True)
def w(p, s): open(p, 'w').write(s)
w(f'{root}/assets/icon.svg', APP); w(f'{tmp}/small.svg', APP_SMALL); w(f'{here}/tnote.svg', TN); w(f'{here}/txt.svg', TX)
r = lambda src, n, out: subprocess.run(['rsvg-convert', '-w', str(n), '-h', str(n), src, '-o', out], check=True)
r(f'{root}/assets/icon.svg', 512, f'{root}/renderer/icon.png'); r(f'{root}/assets/icon.svg', 512, f'{here}/icon.png')
def ico(src_for, name):
    ps = []
    for n in [16, 20, 24, 32, 40, 48, 64, 128, 256]:
        o = f'{tmp}/{name}{n}.png'; r(src_for(n), n, o); ps.append(o)
    subprocess.run(['convert', *ps, f'{here}/{name}.ico'], check=True)
ico(lambda n: f'{tmp}/small.svg' if n <= 32 else f'{root}/assets/icon.svg', 'icon')
ico(lambda n: f'{here}/tnote.svg', 'tnote')
ico(lambda n: f'{here}/txt.svg', 'txt')
print('icons done')
