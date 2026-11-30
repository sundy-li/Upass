"""Check the deploy surface, local links, anchors and screenshot metadata offline."""
import re
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1] / 'site'


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids = set()
        self.anchors = []
        self.headings = 0
        self.lang = None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if tag == 'html':
            self.lang = a.get('lang')
        if 'id' in a:
            assert a['id'] not in self.ids, f"Duplicate id: {a['id']}"
            self.ids.add(a['id'])
        if tag == 'h1':
            self.headings += 1
        if tag == 'img':
            assert all(k in a for k in ('alt', 'width', 'height', 'src'))
        for ref in (a.get('src', ''), a.get('href', ''),
                    a.get('content', '') if a.get('property') == 'og:image' else ''):
            path = urlsplit(ref).path.lstrip('/')
            if path.endswith('.webp'):
                assert path.startswith('media/en/') == (self.lang == 'en'), f'Wrong screenshot locale: {ref}'
                assert (ROOT / path).is_file(), ref
        for key in ('href', 'src'):
            if key not in a:
                continue
            u = urlsplit(a[key])
            if u.scheme:
                assert u.scheme == 'https' and u.hostname
            elif u.path:
                f = (ROOT / u.path).resolve()
                assert f.is_relative_to(ROOT) and f.is_file(), a[key]
            elif u.fragment:
                self.anchors.append(u.fragment)


for filename, lang in [('index.html', 'en'), ('zh.html', 'zh-Hans')]:
    page = Page()
    html = (ROOT / filename).read_text(encoding='utf-8')
    if lang == 'en':
        assert not re.search(r'[\u3400-\u9fff]', html), 'Chinese text on the English homepage'
    page.feed(html)
    assert page.lang == lang and page.headings == 1 and set(page.anchors) <= page.ids, filename
for f in ROOT.rglob('*'):
    if f.is_file():
        assert not f.is_symlink() and (f.name == '_headers' or f.suffix in {'.html', '.css', '.svg', '.webp'}), f
print('Verified static assets, local links and page anchors.')
