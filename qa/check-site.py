"""Check the deploy surface, local links, anchors and screenshot metadata offline."""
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
    page.feed((ROOT / filename).read_text(encoding='utf-8'))
    assert page.lang == lang and page.headings == 1 and set(page.anchors) <= page.ids, filename
for f in ROOT.rglob('*'):
    if f.is_file():
        assert not f.is_symlink() and (f.name == '_headers' or f.suffix in {'.html', '.css', '.svg', '.webp'}), f
print('Verified static assets, local links and page anchors.')
