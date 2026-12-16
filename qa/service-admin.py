"""uv run --with playwright --with pexpect python qa/service-admin.py (Chrome, disposable DB)."""
import os
import socket
import subprocess
import tempfile
import time
from pathlib import Path
from playwright.sync_api import sync_playwright, expect


def address():
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        return '127.0.0.1:%d' % sock.getsockname()[1]


with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
    env = dict(os.environ, UPASS_DB=str(Path(tmp) / 'qa.db'), HOME=tmp)
    cmd = ['dist/Upass-0.1.9/upass', 'server']
    browser = pw.chromium.launch(channel='chrome', headless=True)
    admin = address()
    server = subprocess.Popen(cmd + ['--bind', address(), '--admin-bind', admin], env=env)
    try:
        page = browser.new_page()
        errors = []
        page.on('pageerror', lambda e: errors.append(str(e)))
        for _ in range(80):
            if server.poll() is not None:
                raise RuntimeError('test server failed')
            try:
                with socket.create_connection(('127.0.0.1', int(admin.split(':')[1]))):
                    break
            except OSError:
                time.sleep(.05)
        page.goto('http://' + admin)
        import pexpect
        with pexpect.spawn(cmd[0], cmd[1:] + ['web', '--admin-bind', admin, '--no-open'], env=env, encoding='utf8') as login:
            login.expect(pexpect.EOF)
            page.fill('#code', login.before.strip().split()[-1])
        page.click('#login button')
        page.click('#createAccount')
        page.fill('#editor input', 'qa-ci')
        page.click('#submit')
        expect(page.locator('#accountList')).to_contain_text('qa-ci')
        page.get_by_text('查看日志', exact=True).click()
        expect(page.locator('#events')).to_contain_text('创建账户')
        page.get_by_text('停用', exact=True).click()
        page.fill('#editor input', 'wrong')
        page.click('#submit')
        expect(page.locator('#error')).to_contain_text('不匹配')
        page.fill('#editor input', 'qa-ci')
        page.click('#submit')
        expect(page.locator('#accountList')).to_contain_text('已停用')
        expect(page.locator('#events')).to_contain_text('停用账户')
        page.select_option('#grantFilter', 'rotation')
        expect(page.locator('#inventory')).to_contain_text('暂无符合条件')
        assert not errors, errors
        print('PASS: isolated Chrome service admin')
    finally:
        server.terminate()
        server.wait(timeout=10)
        browser.close()
