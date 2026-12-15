"""uv run --with playwright python qa/chrome-extension.py (install Playwright Chromium first).
Uses a disposable profile, in-memory Rust vault and an intercepted HTTPS test page.
"""
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
from playwright.sync_api import sync_playwright, expect

ROOT = Path(__file__).resolve().parents[1]
SITE = 'https://qa.example.test'
PROVIDER = 'https://identity.example.test'
JS_LOGIN = '<section><input type="tel" autocomplete="username"><input type="password" autocomplete="current-password"><button type="button" onclick="this.parentElement.hidden=true">登录</button></section>'
EXT = 'chrome-extension://bljkeikdecochfageflegpljngdiimel'
FORM = '<form method="post" action="/signed-in"><label>账号<input name="user" autocomplete="username" required></label><label>密码<input name="pass" type="password" autocomplete="current-password" required></label><button>登录</button></form>'

def exercise(tmp, code):
    # Equivalent to the user granting just the synthetic test host. No <all_urls>.
    ext = tmp / 'extension'
    shutil.copytree(Path(os.environ.get('UPASS_TEST_EXTENSION', ROOT / 'extension')), ext)
    manifest = ext / 'manifest.json'
    config = json.loads(manifest.read_text())
    config['host_permissions'] = [origin + '/*' for origin in (SITE, PROVIDER)]
    bridge = ext / 'bridge.js'
    endpoint = 'ws://127.0.0.1:47631'
    assert endpoint in bridge.read_text() and endpoint in config['content_security_policy']['extension_pages']
    bridge.write_text(bridge.read_text().replace(endpoint, 'ws://127.0.0.1:47632'))
    config['content_security_policy']['extension_pages'] = config['content_security_policy']['extension_pages'].replace(endpoint, 'ws://127.0.0.1:47632')
    manifest.write_text(json.dumps(config))
    with sync_playwright() as pw:
        def launch(): return pw.chromium.launch_persistent_context(tmp / 'profile', channel='chromium',
            executable_path=os.environ.get('UPASS_TEST_CHROMIUM'), headless=True,
            args=[f'--disable-extensions-except={ext}', f'--load-extension={ext}'])
        browser = launch()
        def fixture(route):
            html = '<p>已提交</p>' if route.request.method == 'POST' else FORM
            if route.request.url.endswith('/embed'):
                html = f'<iframe src="{PROVIDER}/provider"></iframe>'
            if route.request.url.endswith('/js-login'):
                html = JS_LOGIN
            if route.request.url.endswith('/lazy'):
                html = '<main></main><script>setTimeout(() => document.querySelector("main").innerHTML=' + json.dumps(FORM) + ', 1000)</script>'
            route.fulfill(body=html, content_type='text/html; charset=utf-8')
        browser.route(SITE + '/**', fixture)
        browser.route(PROVIDER + '/**', lambda route: route.fulfill(body=JS_LOGIN, content_type='text/html; charset=utf-8'))
        page = browser.pages[0]
        page.goto(SITE + '/login')
        ui = browser.new_page()
        ui.goto(EXT + '/popup.html')
        page.bring_to_front()
        ui.reload(wait_until='networkidle')
        # Host remains the active tab, just as it is beneath a toolbar popup.
        def click(id): ui.locator('#' + id).evaluate('(button) => button.click()')
        expect(ui.locator('#origin')).to_have_text(SITE)
        # Model the optional-permission denial in the popup. The fixture host grant
        # still supplies the activeTab access a real toolbar click would supply.
        ui.evaluate('''() => {
            globalThis.prompted = [];
            chrome.permissions.request = async ({origins}) => { prompted.push(...origins); return false; };
            chrome.permissions.contains = async () => false;
        }''')
        ui.locator('#code').fill(code)
        ui.locator('#pair').evaluate('(form) => form.requestSubmit()')
        expect(ui.locator('#status')).to_contain_text('尚未获得本站授权'); expect(ui.locator('#allowRemember')).to_be_visible()
        assert ui.evaluate('prompted') == [SITE + '/*']
        assert not ui.evaluate("async key => (await chrome.storage.session.get(key))[key]", 'remember:' + SITE)
        ui.reload(wait_until='networkidle')  # Real permissions APIs again; reuse session without a code.
        expect(ui.locator('#vault')).to_be_visible()
        user, password = page.locator('input').all()
        user.fill('demo'); password.fill('fixture-only')
        click('save'); expect(ui.locator('#status')).to_contain_text('保存到本机')
        click('verify'); expect(ui.locator('#status')).to_contain_text('与库中一致')
        click('show'); expect(ui.locator('#secret')).to_have_text('fixture-only'); click('show')
        user.fill(''); password.fill(''); click('fill'); expect(ui.locator('#status')).to_contain_text('已填充并核对')
        expect(password).to_have_value('fixture-only')
        ui.locator('#generateNew').evaluate("b => b.closest('details').open=true")
        password.evaluate("b => { b.autocomplete='new-password'; b.value=''; }"); click('generateNew')
        expect(ui.locator('#status')).to_contain_text('尚未保存'); assert len(password.input_value())==24
        click('updateNew'); expect(ui.locator('#status')).to_contain_text('已更新所选账号')
        # Wait for a fresh completion, not the prior identical status message.
        ui.locator('#status').evaluate("e => e.textContent=''")
        password.fill('fixture-only'); click('updateNew'); expect(ui.locator('#status')).to_contain_text('原密码保留')
        password.evaluate("b => b.autocomplete='current-password'")
        # Same isolated-world function and document binding used by the OTP popup.
        page.locator('form').evaluate("f => f.insertAdjacentHTML('beforeend','<input id=otp autocomplete=one-time-code>')")
        def otp():
            return ui.evaluate('''async () => { const {activeSite,fieldAction}=await import('./site.js');
                try { const ctx=await activeSite(), probe=await fieldAction(ctx,'otp-probe');
                return (await fieldAction(ctx,'otp-fill',{secret:'012345',until:Date.now()+20000},probe.documentId)).result;
                } catch { return false; } }''')
        assert otp(); expect(page.locator('#otp')).to_have_value('012345'); assert not otp()
        page.locator('#otp').fill(''); page.locator('form').evaluate("f => f.method='get'"); assert not otp()
        page.locator('form').evaluate("f => { f.method='post'; document.querySelector('#otp').remove(); }")
        password.fill(''); password.evaluate("el => el.addEventListener('input', () => el.value = '', {once:true})")
        click('fill'); expect(ui.locator('#status')).to_contain_text('未能确认填充')
        page.locator('form').evaluate("f => f.method='GET'")
        click('fill'); expect(ui.locator('#status')).to_contain_text('没有可用的同源登录表单')
        expect(password).to_have_value(''); page.locator('form').evaluate("f => f.method='post'")
        password.fill(''); page.locator('form').evaluate('(f) => f.action="https://other.example.test/"')
        click('fill'); expect(ui.locator('#status')).to_contain_text('没有可用的同源登录表单')
        expect(password).to_have_value('')
        click('auto'); expect(ui.locator('#status')).to_contain_text('已启用')
        page.goto(SITE + '/lazy'); expect(password).to_have_value('fixture-only')
        click('auto'); expect(ui.locator('#status')).to_contain_text('已关闭')
        page.goto(SITE + '/login')
        expect(ui.locator('#remember')).to_be_checked(); expect(ui.locator('#arm')).to_be_disabled()
        click('remember'); expect(ui.locator('#status')).to_contain_text('已关闭此站点的自动记住')
        ui.reload(wait_until='networkidle'); expect(ui.locator('#remember')).not_to_be_checked()
        click('arm'); expect(ui.locator('#status')).to_contain_text('已授权此表单一次')
        click('arm'); expect(ui.locator('#status')).to_contain_text('已取消')
        click('arm'); expect(ui.locator('#status')).to_contain_text('已授权此表单一次')
        user.fill('second'); password.fill('second-fixture'); page.get_by_text('登录', exact=True).click()
        expect(page.locator('p')).to_have_text('已提交')
        ui.wait_for_function("async () => (await chrome.storage.session.get('lastSubmit')).lastSubmit?.text.includes('已记住')")
        ui.reload(wait_until='networkidle'); expect(ui.locator('#entries option')).to_have_count(2)
        expect(ui.locator('#receipt')).to_contain_text('提交时已记住')
        page.goto(SITE + '/login'); expect(password).to_have_value('')
        click('remember'); expect(ui.locator('#status')).to_contain_text('已启用自动记住')
        # New page and two submissions without arming the form or reopening the popup.
        for account in ('third', 'fourth'):
            page.goto(SITE + '/lazy'); user.fill(account); password.fill('site-fixture')
            previous = ui.evaluate("async () => (await chrome.storage.session.get('lastSubmit')).lastSubmit.at")
            page.get_by_text('登录', exact=True).click()
            ui.wait_for_function("async prev => {const r=(await chrome.storage.session.get('lastSubmit')).lastSubmit;return r.at>prev && r.text.includes('已记住')}", arg=previous)
        ui.reload(wait_until='networkidle'); expect(ui.locator('#entries option')).to_have_count(4)
        expect(ui.locator('#support')).to_contain_text('当前未识别')
        click('remember'); expect(ui.locator('#status')).to_contain_text('已关闭此站点的自动记住')
        page.goto(SITE + '/login'); user.fill('not-saved'); password.fill('unsaved'); page.get_by_text('登录', exact=True).click()
        ui.reload(wait_until='networkidle'); expect(ui.locator('#entries option')).to_have_count(4)
        page.goto(SITE + '/login')
        click('remember'); expect(ui.locator('#status')).to_contain_text('已启用自动记住')
        page.goto(SITE + '/js-login'); user.fill('js-account'); password.fill('js-sample')
        page.get_by_role('button', name='登录').click()
        ui.reload(wait_until='networkidle'); expect(ui.locator('#entries option')).to_have_count(5)
        page.goto(SITE + '/embed'); ui.reload(wait_until='networkidle')
        def provider_submit(name):
            frame = page.frame_locator('iframe')
            frame.locator('input[type=tel]').fill(name); frame.locator('input[type=password]').fill('provider-sample')
            frame.get_by_role('button', name='登录').click()
        provider_submit('never-authorized') # Top-level permission alone cannot authorize a child.
        page.goto(SITE + '/embed'); click('scan'); box = ui.locator('#providerList input')
        expect(box).to_have_count(1); box.evaluate('(b) => b.click()')
        expect(ui.locator('#status')).to_contain_text('将按 ' + PROVIDER)
        provider_submit('embedded')
        ui.wait_for_function('async origin => (await chrome.storage.session.get("lastSubmit")).lastSubmit?.origin === origin', arg=PROVIDER)
        ui.reload(wait_until='networkidle'); expect(ui.locator('#receipt')).to_contain_text(PROVIDER)
        expect(ui.locator('#entries option')).to_have_count(5) # Not saved against the outer site.
        page.goto(SITE + '/embed'); provider_submit('embedded-again')
        ui.reload(wait_until='networkidle'); click('scan'); expect(box).to_be_checked(); box.evaluate('(b) => b.click()')
        expect(ui.locator('#status')).to_contain_text('已撤销')
        page.goto(SITE + '/embed'); provider_submit('revoked')
        page.goto(PROVIDER + '/provider'); ui.reload(wait_until='networkidle')
        expect(ui.locator('#entries option')).to_have_count(2)
        expect(ui.locator('#entries')).to_contain_text('embedded-again')
        page.goto(SITE + '/login'); ui.reload(wait_until='networkidle')
        # Rotate the real bridge key, as after lock/unlock. The open popup must
        # not show cached secrets and must recover without reinstalling the extension.
        (tmp / 'ready.rotate').touch()
        deadline = time.monotonic() + 3
        while not (tmp / 'ready.new').exists() and time.monotonic() < deadline: time.sleep(.05)
        replacement = (tmp / 'ready.new').read_text()
        assert replacement != code
        click('show'); expect(ui.locator('#pair')).to_be_visible()
        expect(ui.locator('#secret')).to_be_hidden()
        ui.locator('#code').fill(replacement); ui.locator('#pair').evaluate('(f) => f.requestSubmit()')
        expect(ui.locator('#vault')).to_be_visible(); expect(ui.locator('#auto')).not_to_be_checked()
        expect(ui.locator('#remember')).to_be_checked(); expect(ui.locator('#allowRemember')).to_be_hidden()
        ui.close()  # The worker, not the popup, must save on the next login.
        page.goto(SITE + '/lazy'); user.fill('default-on'); password.fill('sample-default'); page.get_by_text('登录', exact=True).click()
        expect(page.locator('p')).to_have_text('已提交')
        ui = browser.new_page(); ui.goto(EXT + '/popup.html'); page.bring_to_front(); ui.reload(wait_until='networkidle')
        expect(ui.locator('#entries')).to_contain_text('default-on')
        page.goto(SITE + '/login'); click('forget'); expect(ui.locator('#pair')).to_be_visible(); page.reload(); expect(password).to_have_value('')
        ui.locator('#code').fill('A' * 43)
        ui.locator('#pair').evaluate('(form) => form.requestSubmit()')
        expect(ui.locator('#status')).to_contain_text('未连接')
        (tmp / 'ready.enroll').touch()
        def marker(name):
            path = tmp / ('ready.' + name); deadline = time.monotonic() + 4
            while not path.exists() and time.monotonic() < deadline: time.sleep(.03)
            return path.read_text()
        invitation = marker('invitation'); ui.locator('#code').fill(invitation)
        ui.locator('#pair').evaluate('(f) => f.requestSubmit()'); expect(ui.locator('#vault')).to_be_visible()
        click('auto'); expect(ui.locator('#auto')).to_be_checked()
        # Real restart of the disposable browser/profile. Durable keys cannot be exported.
        assert ui.evaluate('''async () => { const t=await import('./trust.js');const id=(await t.state('code')).code;
            const g=await t.grantFor(id);return !g.key.extractable && !g.wake.extractable;}''')
        browser.close(); browser=launch(); browser.route(SITE + '/**',fixture)
        page=browser.pages[0];page.goto(SITE+'/login');user,password=page.locator('input').all()
        ui=browser.new_page();ui.goto(EXT+'/popup.html');page.bring_to_front();ui.reload(wait_until='networkidle');expect(ui.locator('#auto')).to_be_checked()
        (tmp / 'ready.lock').touch(); ui.reload(wait_until='networkidle');expect(ui.locator('#wake')).to_be_visible();expect(ui.locator('#vault')).to_be_hidden()
        click('wake');marker('focused')
        page.goto(SITE+'/login');user.fill('while-locked');password.fill('never-save');page.get_by_text('登录',exact=True).click()
        ui.wait_for_function("async()=> (await chrome.storage.session.get('lastSubmit')).lastSubmit?.text.includes('已锁定')")
        (tmp / 'ready.unlock').touch();ui.reload(wait_until='networkidle');expect(ui.locator('#vault')).to_be_visible();expect(ui.locator('#auto')).to_be_checked()
        expect(ui.locator('#entries')).not_to_contain_text('while-locked');expect(ui.locator('#entries')).to_contain_text('default-on')
        click('forget'); expect(ui.locator('#pair')).to_be_visible(); ui.reload(wait_until='networkidle');expect(ui.locator('#pair')).to_be_visible()
        browser.close()

if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as work:
        tmp = Path(work)
        marker = tmp / 'ready'
        proc = subprocess.Popen(['cargo','test','--locked','--lib','extension::tests::chromium_fixture','--','--ignored','--exact'], cwd=ROOT,
            env={**os.environ, 'UPASS_CHROME_TEST_MARKER':str(marker)}, start_new_session=True)
        try:
            deadline = time.monotonic() + 240
            while not marker.exists() and time.monotonic() < deadline and proc.poll() is None:
                time.sleep(.1)
            if not marker.is_file(): raise RuntimeError('Rust fixture not ready; check build output and port 47632.')
            exercise(tmp, marker.read_text())
            print('Chrome/Rust integration passed')
        finally:
            if proc.poll() is None: os.killpg(proc.pid, signal.SIGTERM)
            proc.wait()
