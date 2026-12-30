"""Diagrams for the academic documents, drawn as SVG and rendered by Chrome.

Adapted from the builder of the short guide. No third-party modules.

Diagrams (each returns the path of a PNG; give it to k.image)
  k.sequence(name, actors, messages)
        actors: ['Phone', 'Desktop', 'Operator']
        messages: (from_index, to_index, text) or ('note', index, text)
  k.flow(name, nodes, edges, width, height)
        nodes: {key: (x, y, w, h, 'line one\\nline two', tone)}
        edges: (from_key, to_key, label)
"""
import html
import os
import subprocess

CHROME = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'
TONES = {
    'good': ('C8EFD4', '0F4D27'),
    'pending': ('D3E4FF', '0D3B73'),
    'bad': ('FFD6D3', '7D1418'),
    'neutral': ('E7EAF0', '2E3338'),
}


# ---- diagrams ----

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'out')


def _render(name, svg, width, height):
    os.makedirs(OUT, exist_ok=True)
    page = os.path.join(OUT, name + '.html')
    png = os.path.join(OUT, name + '.png')
    with open(page, 'w') as f:
        f.write('<!doctype html><meta charset="utf-8"><body style="margin:0;background:#fff">' + svg)
    subprocess.run(
        [CHROME, '--headless', '--disable-gpu', '--hide-scrollbars', '--force-device-scale-factor=2',
         f'--window-size={width},{height}', f'--screenshot={png}', 'file://' + page],
        check=True, capture_output=True, timeout=60)
    return png


def _svg(width, height, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            'font-family="Times New Roman" font-size="16">'
            '<defs><marker id="a" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" '
            'markerHeight="8" orient="auto-start-reverse"><path d="M0,0L10,5L0,10z" fill="#555"/>'
            '</marker></defs>' + body + '</svg>')


def _text(x, y, text, colour='#222', anchor='middle', weight='normal', size=16):
    lines = text.split('\n')
    top = y - (len(lines) - 1) * size * 0.6
    return ''.join(
        f'<text x="{x}" y="{top + i * size * 1.2}" text-anchor="{anchor}" fill="{colour}" '
        f'font-weight="{weight}" font-size="{size}">{html.escape(line)}</text>'
        for i, line in enumerate(lines))


def _box(x, y, w, h, text, tone, weight='bold'):
    fill, ink = TONES[tone]
    return (f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="#{fill}"/>'
            + _text(x + w / 2, y + h / 2 + 5, text, '#' + ink, weight=weight))


def sequence(name, actors, messages):
    width = 900
    gap = width / len(actors)
    xs = [gap * i + gap / 2 for i in range(len(actors))]
    y = 80
    body = ''
    for m in messages:
        if m[0] == 'note':
            _, i, text = m
            w = min(gap - 10, 280)
            body += _box(xs[i] - w / 2, y - 18, w, 24 + 18 * (text.count('\n') + 1), text, 'pending', 'normal')
            y += 36 + 18 * (text.count('\n') + 1)
        else:
            a, b, text = m
            y += 18 * text.count('\n')
            body += _text((xs[a] + xs[b]) / 2, y - 8, text)
            body += (f'<line x1="{xs[a]}" y1="{y}" x2="{xs[b]}" y2="{y}" stroke="#555" '
                     'stroke-width="1.6" marker-end="url(#a)"/>')
            y += 42
    height = int(y + 10)
    lines = ''.join(f'<line x1="{x}" y1="50" x2="{x}" y2="{height - 10}" stroke="#bbb" '
                    'stroke-dasharray="4 4"/>' for x in xs)
    heads = ''.join(_box(x - 80, 10, 160, 40, a, 'neutral') for x, a in zip(xs, actors))
    return _render(name, _svg(width, height, lines + body + heads), width, height)


def _edge(a, b):
    """Where a line between the centres of two boxes crosses their edges."""
    def clip(box, other):
        x, y, w, h = box[:4]
        cx, cy = x + w / 2, y + h / 2
        ox, oy = other[0] + other[2] / 2, other[1] + other[3] / 2
        dx, dy = ox - cx, oy - cy
        t = min((w / 2) / abs(dx) if dx else 9e9, (h / 2) / abs(dy) if dy else 9e9)
        return cx + dx * t, cy + dy * t
    return clip(a, b), clip(b, a)


def flow(name, nodes, edges, width=900, height=300):
    body = ''
    labels = ''
    pairs = {(e[0], e[1]) for e in edges}
    for start, end, label in edges:
        (x1, y1), (x2, y2) = _edge(nodes[start], nodes[end])
        # Two arrows between the same boxes are drawn side by side.
        if (end, start) in pairs:
            dx, dy = x2 - x1, y2 - y1
            length = (dx * dx + dy * dy) ** 0.5 or 1
            ox, oy = -dy / length * 14, dx / length * 14
            x1, y1, x2, y2 = x1 + ox, y1 + oy, x2 + ox, y2 + oy
        body += (f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="#555" stroke-width="1.6" '
                 'marker-end="url(#a)"/>')
        if label:
            mx, my = (x1 + x2) / 2, (y1 + y2) / 2
            lines = label.split('\n')
            w = max(len(s) for s in lines) * 7.2 + 10
            h = 17 * len(lines) + 4
            labels += f'<rect x="{mx - w / 2}" y="{my - h / 2}" width="{w}" height="{h}" fill="#fff"/>'
            labels += _text(mx, my + 5, label, size=13)
    boxes = ''.join(_box(*node[:4], node[4], node[5]) for node in nodes.values())
    return _render(name, _svg(width, height, body + boxes + labels), width, height)


def raw(name, width, height, body):
    """A drawing made by hand from the helpers above."""
    return _render(name, _svg(width, height, body), width, height)


def line(x1, y1, x2, y2, colour='#555', dash='', arrow=False):
    head = ' marker-end="url(#a)"' if arrow else ''
    return (f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{colour}" stroke-width="1.6" '
            f'stroke-dasharray="{dash}"{head}/>')


def rect(x, y, w, h, fill, stroke='#777'):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#{fill}" stroke="{stroke}"/>'


def fields(name, parts, numbered=True):
    """A row of byte fields. parts: [(bytes, 'label', 'value', tone)]; widths follow the label."""
    width, left = 900, 4
    shares = [max(n, 2.2) for n, *_ in parts]
    unit = (width - 2 * left) / sum(shares)
    body, x, offset = '', left, 0
    for (count, label, value, tone), share in zip(parts, shares):
        w = share * unit
        fill, ink = TONES[tone]
        if numbered:
            span = str(offset) if count == 1 else f'{offset} to {offset + count - 1}'
            body += _text(x + w / 2, 18, span, '#555', size=14)
        body += rect(x, 28, w, 46, fill) + _text(x + w / 2, 56, value, '#' + ink, size=15)
        body += _text(x + w / 2, 98, label, size=14)
        x, offset = x + w, offset + count
    return raw(name, width, 128, body)
