"""Writes a Markdown copy of each Word document in docs/, for reading on GitHub:  python3 to_markdown.py

Reads only the formatting these documents use. Pictures are copied to docs/images/."""
import os
import re
import shutil
import zipfile
import xml.etree.ElementTree as ET

DOCS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FILES = {
    'proximity-logger-documentation.docx': 'guide.md',
    'proximity-logger-protocol.docx': 'protocol.md',
    'proximity-logger-specification.docx': 'specification.md',
}
W = '{http://schemas.openxmlformats.org/wordprocessingml/2006/main}'
R = '{http://schemas.openxmlformats.org/officeDocument/2006/relationships}'
A = '{http://schemas.openxmlformats.org/drawingml/2006/main}'
HEADINGS = {'Title': 1, 'AbstractHead': 2, 'Heading1': 2, 'Heading2': 3, 'Heading3': 4}


def val(element, path):
    found = element.find(path.replace('w:', W))
    return None if found is None else found.get(W + 'val')


def escape(text):
    text = text.replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;')
    return re.sub(r'([\\*_`~|])', r'\\\1', text)


def slug(heading):
    return re.sub(r'[^\w\- ]', '', heading.lower()).replace(' ', '-')


class Converter:
    def __init__(self, source, target):
        self.zip = zipfile.ZipFile(os.path.join(DOCS, source))
        self.name = target[:-3]
        self.target = target
        rels = ET.fromstring(self.zip.read('word/_rels/document.xml.rels'))
        self.rels = {r.get('Id'): r.get('Target') for r in rels}
        numbering = ET.fromstring(self.zip.read('word/numbering.xml'))
        formats = {a.get(W + 'abstractNumId'): val(a, 'w:lvl/w:numFmt') for a in numbering.iter(W + 'abstractNum')}
        self.lists = {n.get(W + 'numId'): formats[val(n, 'w:abstractNumId')] for n in numbering.iter(W + 'num')}
        self.folder = os.path.join(DOCS, 'images', self.name)
        shutil.rmtree(self.folder, ignore_errors=True)
        os.makedirs(self.folder)
        self.pictures = 0

    def images(self, element):
        out = []
        for blip in element.iter(A + 'blip'):
            self.pictures += 1
            file = f'{self.pictures:02}.png'
            with open(os.path.join(self.folder, file), 'wb') as f:
                f.write(self.zip.read('word/' + self.rels[blip.get(R + 'embed')]))
            out.append(f'![Figure](images/{self.name}/{file})')
        return out

    def text(self, paragraph, plain=False):
        """Inline Markdown. With plain, without emphasis: for headings and table heads."""
        pieces = []
        for run in paragraph.iter(W + 'r'):
            text = ''.join(e.text or '' if e.tag == W + 't' else ' ' for e in run
                           if e.tag in (W + 't', W + 'tab', W + 'br'))
            if not text:
                continue
            props = run.find(W + 'rPr')
            has = lambda tag: props is not None and props.find(W + tag) is not None
            font = None if props is None else props.find(W + 'rFonts')
            style = ('code' if font is not None and font.get(W + 'ascii') == 'Courier New' else
                     '' if plain else '**' if has('b') else '*' if has('i') else '')
            if pieces and pieces[-1][0] == style:
                pieces[-1][1] += text
            else:
                pieces.append([style, text])
        out = ''
        for style, text in pieces:
            if style == 'code':
                out += '`' + text.replace('|', '\\|') + '`'
            elif style and text.strip():
                before = text[:len(text) - len(text.lstrip())]
                after = text[len(text.rstrip()):]
                out += before + style + escape(text.strip()) + style + after
            else:
                out += escape(text)
        return out.replace('\t', ' ').strip()

    def table(self, table):
        rows = [row.findall(W + 'tc') for row in table.findall(W + 'tr')]
        if any(True for _ in table.iter(A + 'blip')):
            def show(cell):
                words = filter(None, (self.text(p) for p in cell.findall(W + 'p')))
                return ' '.join(self.images(cell) + list(words))

            lines = ['| ' + ' | '.join(show(c) for c in row) + ' |' for row in rows]
            return '\n'.join([lines[0], '|' + ' :---: |' * len(rows[0])] + lines[1:])
        if len(rows) == 1 and len(rows[0]) == 1:
            return '\n>\n'.join('> ' + self.text(p) for p in rows[0][0].findall(W + 'p'))

        def line(cells, plain=False):
            return '| ' + ' | '.join(
                '<br>'.join(filter(None, (self.text(p, plain) for p in c.findall(W + 'p')))) for c in cells) + ' |'

        return '\n'.join([line(rows[0], True), '|' + ' --- |' * len(rows[0])] + [line(r) for r in rows[1:]])

    def run(self):
        body = ET.fromstring(self.zip.read('word/document.xml')).find(W + 'body')
        blocks = []  # (kind, text)
        anchors, used, contents = {}, {}, []
        for element in body:
            if element.tag == W + 'tbl':
                blocks.append(('block', self.table(element)))
                continue
            if element.tag != W + 'p':
                continue
            style = val(element, 'w:pPr/w:pStyle')
            pictures = self.images(element)
            if pictures:
                blocks.append(('block', '\n\n'.join(pictures)))
            text = self.text(element, plain=style in HEADINGS or style in ('TOC1', 'TOC2'))
            if style == 'Code':
                raw = ''.join(t.text or '' for t in element.iter(W + 't')).rstrip()
                blocks.append(('code', raw))
            elif not text:
                continue
            elif style in HEADINGS:
                text = ' '.join(text.split())
                base = slug(text)
                anchor = base if base not in used else f'{base}-{used[base]}'
                used[base] = used.get(base, 0) + 1
                for mark in element.iter(W + 'bookmarkStart'):
                    anchors[mark.get(W + 'name')] = anchor
                blocks.append(('block', '#' * HEADINGS[style] + ' ' + text))
            elif style in ('TOC1', 'TOC2'):
                link = element.find(W + 'hyperlink')
                contents.append(len(blocks))
                blocks.append(('list', ('' if style == 'TOC1' else '  ', ' '.join(text.split()), link.get(W + 'anchor'))))
            elif style == 'ListParagraph':
                number = val(element, 'w:pPr/w:numPr/w:numId')
                blocks.append(('list', ('1. ' if self.lists.get(number) == 'decimal' else '- ') + text))
            elif style == 'Caption':
                blocks.append(('block', text))
            elif style in ('Subtitle', 'Byline'):
                blocks.append(('block', f'*{text}*' if style == 'Subtitle' else text))
            else:
                blocks.append(('block', text))
        for i in contents:
            indent, text, anchor = blocks[i][1]
            blocks[i] = ('list', f'{indent}- [{text}](#{anchors[anchor]})')

        out, previous = '', None
        for kind, text in blocks:
            if kind == 'code':
                if previous == 'code':
                    out = out[:-len('\n```')] + '\n' + text + '\n```'
                else:
                    out += '\n\n```text\n' + text + '\n```'
            else:
                out += ('\n' if kind == previous == 'list' else '\n\n') + text
            previous = kind
        out = re.sub(r'`?(?:docs/)?proximity-logger-protocol\.docx`?', '[protocol.md](protocol.md)', out)
        with open(os.path.join(DOCS, self.target), 'w') as f:
            f.write(out.strip() + '\n')
        print(f'{self.target}: {len(out.split())} words, {self.pictures} pictures')


for source, target in FILES.items():
    Converter(source, target).run()
