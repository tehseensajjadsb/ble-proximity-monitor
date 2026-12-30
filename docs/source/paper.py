"""An academic paper written as .docx, for import into Google Docs.

No third-party modules. Sections, figures and tables are numbered as they are added.
Text may use **bold**, *italic* and `code`. Only formatting that Google Docs keeps is used:
named heading styles, plain tables, inline PNG pictures and links to bookmarks.
An HTML copy is written beside the figures, to check the layout.
"""
import html
import os
import re
import struct
import zipfile

import diagrams

TEXT_WIDTH = 9026  # twips: A4 with 1 inch margins
TEXT_CM = 15.9
EMU_PER_CM = 360000
SERIF = 'Times New Roman'
MONO = 'Courier New'


def spans(text):
    """(text, bold, italic, code) pieces."""
    for part in re.split(r'(\*\*[^*]+\*\*|`[^`]+`|(?<![\w*])\*[^*\n]+\*(?![\w*]))', text):
        if part.startswith('**'):
            yield part[2:-2], True, False, False
        elif part.startswith('`'):
            yield part[1:-1], False, False, True
        elif part.startswith('*') and part.endswith('*') and len(part) > 2:
            yield part[1:-1], False, True, False
        elif part:
            yield part, False, False, False


def x(text):
    return html.escape(text, quote=True)


def runs(text, size=None, bold=False, italic=False, colour=None):
    out = ''
    for piece, b, i, code in spans(text):
        props = ''
        if code:
            props += f'<w:rFonts w:ascii="{MONO}" w:hAnsi="{MONO}" w:cs="{MONO}"/>'
        if b or bold:
            props += '<w:b/>'
        if i or italic:
            props += '<w:i/>'
        if colour:
            props += f'<w:color w:val="{colour}"/>'
        if code:
            props += f'<w:sz w:val="{(size or 22) - 3}"/>'
        elif size:
            props += f'<w:sz w:val="{size}"/>'
        out += f'<w:r><w:rPr>{props}</w:rPr><w:t xml:space="preserve">{x(piece)}</w:t></w:r>'
    return out


def para(inner, style=None, extra=''):
    props = (f'<w:pStyle w:val="{style}"/>' if style else '') + extra
    return f'<w:p><w:pPr>{props}</w:pPr>{inner}</w:p>'


def inline_html(text):
    out = ''
    for piece, b, i, code in spans(text):
        piece = x(piece)
        out += f'<b>{piece}</b>' if b else f'<i>{piece}</i>' if i else f'<code>{piece}</code>' if code else piece
    return out


class Paper:
    def __init__(self):
        self.body = []     # docx
        self.page = []     # html
        self.heads = []    # (level, number, text, anchor)
        self.counts = [0, 0, 0]
        self.figures = 0
        self.tables = 0
        self.images = []
        self.lists = 0
        self.contents_at = None
        self.appendix = 0

    # ---- front matter ----

    def title(self, title, subtitle, lines):
        self.body.append(para('', extra='<w:spacing w:before="2400"/>'))
        self.body.append(para(runs(title), 'Title'))
        self.body.append(para(runs(subtitle), 'Subtitle'))
        for line in lines:
            self.body.append(para(runs(line), 'Byline'))
        self.page.append(f'<div class="cover"><h1 class="t">{x(title)}</h1><h2 class="s">{x(subtitle)}</h2>'
                         + ''.join(f'<p class="by">{inline_html(t)}</p>' for t in lines) + '</div>')

    def abstract(self, paragraphs, keywords):
        self.body.append(para(runs('Abstract'), 'AbstractHead'))
        for text in paragraphs:
            self.body.append(para(runs(text), 'Abstract'))
        self.body.append(para(runs('**Keywords:** ' + keywords), 'Abstract'))
        self.page.append('<div class="abstract"><h3>Abstract</h3>'
                         + ''.join(f'<p>{inline_html(t)}</p>' for t in paragraphs)
                         + f'<p><b>Keywords:</b> {x(keywords)}</p></div>')

    def contents(self):
        self.contents_at = (len(self.body), len(self.page))
        self.body.append('')
        self.page.append('')

    # ---- text ----

    def h(self, level, text, numbered=True, new_page=False):
        number = ''
        if numbered:
            self.counts[level - 1] += 1
            for i in range(level, 3):
                self.counts[i] = 0
            number = '.'.join(str(n) for n in self.counts[:level])
        anchor = f'_h{len(self.heads) + 1}'
        self.heads.append((level, number, text, anchor))
        label = f'{number}  {text}' if number else text
        mark = f'<w:bookmarkStart w:id="{len(self.heads)}" w:name="{anchor}"/>'
        end = f'<w:bookmarkEnd w:id="{len(self.heads)}"/>'
        extra = '<w:pageBreakBefore/>' if new_page else ''
        self.body.append(para(mark + runs(label) + end, f'Heading{level}', extra))
        self.page.append(f'<h{level} id="{anchor}" class="h{level}{" np" if new_page else ""}">'
                         f'{inline_html(label)}</h{level}>')

    def p(self, text):
        self.body.append(para(runs(text)))
        self.page.append(f'<p>{inline_html(text)}</p>')

    def bullets(self, items, numbered=False):
        if numbered:
            self.lists += 1
            num = 100 + self.lists
        else:
            num = 1
        props = f'<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{num}"/></w:numPr>'
        self.body.extend(para(runs(t), 'ListParagraph', props) for t in items)
        tag = 'ol' if numbered else 'ul'
        self.page.append(f'<{tag}>' + ''.join(f'<li>{inline_html(t)}</li>' for t in items) + f'</{tag}>')

    def steps(self, items):
        self.bullets(items, numbered=True)

    def code(self, text):
        for i, line in enumerate(text.split('\n')):
            run = f'<w:r><w:t xml:space="preserve">{x(line) or " "}</w:t></w:r>'
            self.body.append(para(run, 'Code', '' if i else '<w:spacing w:before="80"/>'))
        self.page.append(f'<pre>{x(text)}</pre>')

    # ---- floats ----

    def table(self, caption, head, rows, widths=None):
        """A cell is text, or (text, tone) with a tone from diagrams.TONES."""
        self.tables += 1
        widths = widths or [1 / len(head)] * len(head)
        twips = [int(TEXT_WIDTH * f) for f in widths]
        label = f'**Table {self.tables}.** {caption}'
        self.body.append(para(runs(label), 'Caption', '<w:keepNext/>'))
        tight = '<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/><w:jc w:val="left"/>'

        def cell(width, text, fill=None, bold=False, ink=None):
            shade = f'<w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>' if fill else ''
            return (f'<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>{shade}</w:tcPr>'
                    f'{para(runs(text, 19, bold=bold, colour=ink), extra=tight)}</w:tc>')

        out = ('<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>'
               + ''.join(cell(w, t, 'E7EAF0', True) for w, t in zip(twips, head)) + '</w:tr>')
        shown = '<table><tr>' + ''.join(
            f'<th style="width:{f * 100}%">{inline_html(t)}</th>' for t, f in zip(head, widths)) + '</tr>'
        for row in rows:
            cells = ''
            shown += '<tr>'
            for width, value in zip(twips, row):
                text, tone = value if isinstance(value, tuple) else (value, None)
                fill, ink = diagrams.TONES[tone] if tone else (None, None)
                cells += cell(width, text, fill, False, ink)
                style = f' style="background:#{fill};color:#{ink}"' if tone else ''
                shown += f'<td{style}>{inline_html(text)}</td>'
            out += f'<w:tr><w:trPr><w:cantSplit/></w:trPr>{cells}</w:tr>'
            shown += '</tr>'
        edges = ''.join(f'<w:{s} w:val="single" w:sz="4" w:space="0" w:color="8A8F99"/>'
                        for s in ('top', 'left', 'bottom', 'right', 'insideH', 'insideV'))
        margins = ''.join(f'<w:{s} w:w="{w}" w:type="dxa"/>'
                          for s, w in (('top', 40), ('left', 90), ('bottom', 40), ('right', 90)))
        grid = ''.join(f'<w:gridCol w:w="{w}"/>' for w in twips)
        self.body.append(
            f'<w:tbl><w:tblPr><w:tblW w:w="{sum(twips)}" w:type="dxa"/><w:jc w:val="center"/>'
            f'<w:tblBorders>{edges}</w:tblBorders><w:tblLayout w:type="fixed"/>'
            f'<w:tblCellMar>{margins}</w:tblCellMar></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{out}</w:tbl>')
        self.body.append(para('', extra='<w:spacing w:after="0"/>'))
        self.page.append(f'<p class="cap">{inline_html(label)}</p>' + shown + '</table>')

    def figure(self, caption, path, width_cm=TEXT_CM):
        self.figures += 1
        label = f'**Figure {self.figures}.** {caption}'
        centre = '<w:keepNext/><w:jc w:val="center"/><w:spacing w:before="120" w:after="40"/>'
        self.body.append(para(self._drawing(path, width_cm), extra=centre))
        self.body.append(para(runs(label), 'Caption'))
        self.page.append(f'<figure><img src="file://{path}" style="width:{width_cm}cm">'
                         f'<figcaption>{inline_html(label)}</figcaption></figure>')

    def figure_row(self, caption, paths, width_cm):
        """Pictures side by side, under one caption."""
        self.figures += 1
        label = f'**Figure {self.figures}.** {caption}'
        width = TEXT_WIDTH // len(paths)
        centre = '<w:keepNext/><w:jc w:val="center"/><w:spacing w:after="0"/>'
        cells = ''.join(f'<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/></w:tcPr>'
                        f'{para(self._drawing(p, width_cm), extra=centre)}</w:tc>' for p in paths)
        none = ''.join(f'<w:{s} w:val="nil"/>' for s in ('top', 'left', 'bottom', 'right', 'insideH', 'insideV'))
        grid = f'<w:gridCol w:w="{width}"/>' * len(paths)
        self.body.append(f'<w:tbl><w:tblPr><w:tblW w:w="{width * len(paths)}" w:type="dxa"/>'
                         f'<w:tblBorders>{none}</w:tblBorders><w:tblLayout w:type="fixed"/></w:tblPr>'
                         f'<w:tblGrid>{grid}</w:tblGrid><w:tr><w:trPr><w:cantSplit/></w:trPr>{cells}</w:tr></w:tbl>')
        self.body.append(para(runs(label), 'Caption'))
        self.page.append('<figure class="row">' + ''.join(
            f'<img src="file://{p}" style="width:{width_cm}cm">' for p in paths)
            + f'<figcaption>{inline_html(label)}</figcaption></figure>')

    def references(self, items):
        self.h(1, 'References', numbered=False, new_page=False)
        for i, text in enumerate(items, 1):
            self.body.append(para(runs(f'[{i}]\t{text}'), 'Reference'))
            self.page.append(f'<p class="ref">[{i}] {inline_html(text)}</p>')

    # ---- output ----

    def _drawing(self, path, width_cm):
        self.images.append(path)
        n = len(self.images)
        with open(path, 'rb') as f:
            w, h = struct.unpack('>II', f.read(24)[16:24])
        cx = int(width_cm * EMU_PER_CM)
        cy = int(cx * h / w)
        return (
            '<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0">'
            f'<wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{n}" name="Picture {n}"/>'
            '<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture">'
            f'<pic:pic><pic:nvPicPr><pic:cNvPr id="{n}" name="image{n}.png"/><pic:cNvPicPr/></pic:nvPicPr>'
            f'<pic:blipFill><a:blip r:embed="rIdImg{n}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>'
            f'<pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>'
            '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>'
            '</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')

    def _fill_contents(self):
        if self.contents_at is None:
            return
        body_at, page_at = self.contents_at
        entries = [para(runs('Contents'), 'AbstractHead', '<w:pageBreakBefore/>')]
        shown = '<div class="toc"><h3>Contents</h3>'
        for level, number, text, anchor in self.heads:
            if level > 2:
                continue
            label = f'{number}  {text}' if number else text
            entries.append(para(f'<w:hyperlink w:anchor="{anchor}">{runs(label)}</w:hyperlink>', f'TOC{level}'))
            shown += f'<p class="t{level}"><a href="#{anchor}">{inline_html(label)}</a></p>'
        self.body[body_at] = ''.join(entries)
        self.page[page_at] = shown + '</div>'

    def save(self, path, running_head):
        self._fill_contents()
        ns = ('xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" '
              'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
              'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" '
              'xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
              'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"')
        head = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
        section = ('<w:sectPr><w:headerReference w:type="default" r:id="rIdHeader"/>'
                   '<w:footerReference w:type="default" r:id="rIdFooter"/>'
                   '<w:pgSz w:w="11906" w:h="16838"/>'
                   '<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" '
                   'w:footer="708" w:gutter="0"/><w:titlePg/></w:sectPr>')
        office = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
        word = 'application/vnd.openxmlformats-officedocument.wordprocessingml'

        def rel(i, kind, target):
            return f'<Relationship Id="{i}" Type="{office}/{kind}" Target="{target}"/>'

        def rels(items):
            return (head + '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                    + ''.join(items) + '</Relationships>')

        parts = {
            '[Content_Types].xml': head + (
                '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                '<Default Extension="xml" ContentType="application/xml"/>'
                '<Default Extension="png" ContentType="image/png"/>'
                + ''.join(f'<Override PartName="/word/{n}.xml" ContentType="{word}.{t}+xml"/>' for n, t in (
                    ('document', 'document.main'), ('styles', 'styles'), ('numbering', 'numbering'),
                    ('header1', 'header'), ('footer1', 'footer'))) + '</Types>'),
            '_rels/.rels': rels([rel('rId1', 'officeDocument', 'word/document.xml')]),
            'word/_rels/document.xml.rels': rels(
                [rel('rIdStyles', 'styles', 'styles.xml'), rel('rIdNumbering', 'numbering', 'numbering.xml'),
                 rel('rIdHeader', 'header', 'header1.xml'), rel('rIdFooter', 'footer', 'footer1.xml')]
                + [rel(f'rIdImg{i}', 'image', f'media/image{i}.png') for i in range(1, len(self.images) + 1)]),
            'word/document.xml': head + f'<w:document {ns}><w:body>{"".join(self.body)}{section}</w:body></w:document>',
            'word/styles.xml': head + styles(ns),
            'word/numbering.xml': head + numbering(ns, self.lists),
            'word/header1.xml': head + f'<w:hdr {ns}>' + para(runs(running_head), 'Header') + '</w:hdr>',
            'word/footer1.xml': head + f'<w:ftr {ns}>' + para(
                '<w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple>', 'Footer') + '</w:ftr>',
        }
        with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
            for name, data in parts.items():
                z.writestr(name, data)
            for i, image in enumerate(self.images, 1):
                z.write(image, f'word/media/image{i}.png')
        os.makedirs(diagrams.OUT, exist_ok=True)
        preview = os.path.join(diagrams.OUT, os.path.basename(path).replace('.docx', '.html'))
        with open(preview, 'w') as f:
            f.write(f'<!doctype html><meta charset="utf-8"><style>{CSS}</style>' + ''.join(self.page))
        print(f'{os.path.basename(path)}: {len(self.heads)} sections, {self.figures} figures, '
              f'{self.tables} tables')


def styles(ns):
    def style(key, name, size, p='', r='', based='Normal', after=None):
        follow = f'<w:next w:val="{after}"/>' if after else ''
        return (f'<w:style w:type="paragraph" w:styleId="{key}"><w:name w:val="{name}"/>'
                f'<w:basedOn w:val="{based}"/>{follow}<w:qFormat/><w:pPr>{p}</w:pPr>'
                f'<w:rPr>{r}<w:sz w:val="{size}"/></w:rPr></w:style>')

    def space(before, after):
        return f'<w:spacing w:before="{before}" w:after="{after}"/>'

    centre = '<w:jc w:val="center"/>'
    left = '<w:jc w:val="left"/>'
    keep = '<w:keepNext/>' + left
    out = (f'<w:styles {ns}><w:docDefaults><w:rPrDefault><w:rPr>'
           f'<w:rFonts w:ascii="{SERIF}" w:hAnsi="{SERIF}" w:cs="{SERIF}" w:eastAsia="{SERIF}"/>'
           '<w:sz w:val="22"/><w:lang w:val="en-GB"/></w:rPr></w:rPrDefault>'
           '<w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="264" w:lineRule="auto"/></w:pPr></w:pPrDefault>'
           '</w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal">'
           '<w:name w:val="Normal"/><w:qFormat/><w:pPr><w:jc w:val="both"/></w:pPr></w:style>')
    out += style('Title', 'Title', 48, centre + space(0, 240), '<w:b/>')
    out += style('Subtitle', 'Subtitle', 28, centre + space(0, 600), '<w:i/>')
    out += style('Byline', 'Byline', 22, centre + space(0, 80))
    out += style('AbstractHead', 'Abstract Heading', 24, centre + space(600, 160) + '<w:keepNext/>', '<w:b/>')
    out += style('Abstract', 'Abstract', 21, '<w:ind w:left="567" w:right="567"/>')
    for level, size, before in ((1, 30, 360), (2, 25, 240), (3, 22, 160)):
        italic = '<w:i/>' if level == 3 else ''
        out += style(f'Heading{level}', f'heading {level}', size,
                     keep + space(before, 120) + f'<w:outlineLvl w:val="{level - 1}"/>',
                     '<w:b/>' + italic, after='Normal')
    out += style('TOC1', 'toc 1', 22, left + space(80, 20), '<w:b/>')
    out += style('TOC2', 'toc 2', 21, left + space(0, 0) + '<w:ind w:left="440"/>')
    out += style('ListParagraph', 'List Paragraph', 22, space(0, 60))
    out += style('Caption', 'caption', 19, centre + space(60, 200))
    out += style('Code', 'Code', 18, left + '<w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/>'
                 '<w:shd w:val="clear" w:color="auto" w:fill="F2F3F5"/><w:ind w:left="284" w:right="284"/>',
                 f'<w:rFonts w:ascii="{MONO}" w:hAnsi="{MONO}" w:cs="{MONO}"/>')
    out += style('Reference', 'Reference', 20, left + '<w:tabs><w:tab w:val="left" w:pos="567"/></w:tabs>'
                 '<w:ind w:left="567" w:hanging="567"/>' + space(0, 80))
    out += style('Header', 'header', 18, '<w:jc w:val="right"/>' + space(0, 0), '<w:i/><w:color w:val="555555"/>')
    out += style('Footer', 'footer', 20, centre + space(0, 0))
    return out + '</w:styles>'


def numbering(ns, lists):
    def abstract(i, fmt, text):
        return (f'<w:abstractNum w:abstractNumId="{i}"><w:lvl w:ilvl="0"><w:start w:val="1"/>'
                f'<w:numFmt w:val="{fmt}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/>'
                '<w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>')

    out = f'<w:numbering {ns}>' + abstract(0, 'bullet', '\u2022')
    out += ''.join(abstract(i, 'decimal', '%1.') for i in range(1, lists + 1))
    out += '<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>'
    # A list of its own for each numbered list, so that each starts at 1.
    out += ''.join(f'<w:num w:numId="{100 + i}"><w:abstractNumId w:val="{i}"/></w:num>'
                   for i in range(1, lists + 1))
    return out + '</w:numbering>'


CSS = ('@page{size:A4;margin:25.4mm;@bottom-center{content:counter(page)}}'
       'body{font:11pt/1.3 "Times New Roman";margin:0;text-align:justify}'
       '.cover{text-align:center;padding-top:30mm}h1.t{font-size:24pt}h2.s{font-size:14pt;font-style:italic;'
       'font-weight:normal}.by{text-align:center;margin:2pt}.abstract{margin:30pt 10mm 0}'
       '.abstract h3,.toc h3{text-align:center}.toc{break-before:page}.toc p{margin:0}.toc .t1{font-weight:bold;'
       'margin-top:5pt}.toc .t2{margin-left:8mm}a{color:inherit;text-decoration:none}'
       'h1.h1{font-size:15pt;text-align:left}h2{font-size:12.5pt;text-align:left}h3{font-size:11pt;'
       'text-align:left}.np{break-before:page}h1,h2,h3,.cap{break-after:avoid}table{border-collapse:collapse;'
       'width:100%;margin-bottom:10pt;font-size:9.5pt;text-align:left}td,th{border:0.5pt solid #8a8f99;'
       'padding:2pt 4.5pt;text-align:left;vertical-align:top}th{background:#e7eaf0}tr,figure{break-inside:avoid}'
       '.cap,figcaption{font-size:9.5pt;text-align:center}figure{margin:6pt 0;text-align:center}'
       'img{max-width:100%}.row img{margin:0 2mm}pre{background:#f2f3f5;font:9pt "Courier New";padding:5pt 8pt;'
       'white-space:pre-wrap}code{font:9.5pt "Courier New";overflow-wrap:anywhere}'
       '.ref{margin:0 0 4pt 10mm;text-indent:-10mm;text-align:left;font-size:10pt}')
