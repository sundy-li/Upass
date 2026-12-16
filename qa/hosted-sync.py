"""Real Rust clients + WSGI over loopback TLS; isolated database, CA, token and vaults."""
import os
from pathlib import Path
import sqlite3
import ssl
import subprocess
import sys
import tempfile
import threading
from wsgiref.simple_server import make_server, WSGIRequestHandler

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT/'server'))
from rust_sync import app, provision


class Quiet(WSGIRequestHandler):
    def log_message(self, *args):
        pass


with tempfile.TemporaryDirectory() as directory:
    tmp = Path(directory)
    os.environ['UPASS_DB'] = str(tmp/'vaults.db')
    os.environ['UPASS_TEST_LEGACY_FIRST']='1'
    slot, token = provision()
    def openssl(*args):
        subprocess.run(['openssl', *args], cwd=tmp, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    (tmp/'ca.cnf').write_text('[req]\ndistinguished_name=dn\nx509_extensions=ca\n[dn]\n[ca]\nbasicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign\n')
    openssl('req','-new','-x509','-newkey','rsa:2048','-nodes','-days','1','-subj','/CN=Upass test CA','-config','ca.cnf','-keyout','ca.key','-out','ca.pem')
    openssl('req','-new','-newkey','rsa:2048','-nodes','-subj','/CN=localhost','-keyout','leaf.key','-out','leaf.csr')
    (tmp/'ext').write_text('subjectAltName=IP:127.0.0.1\nbasicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n')
    openssl('x509','-req','-days','1','-in','leaf.csr','-CA','ca.pem','-CAkey','ca.key','-CAcreateserial','-extfile','ext','-out','leaf.pem')
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(tmp/'leaf.pem',tmp/'leaf.key')
    with make_server('127.0.0.1',0,app,handler_class=Quiet) as server:
        server.socket = ctx.wrap_socket(server.socket,server_side=True)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        env = os.environ | {'UPASS_TEST_URL':f'https://127.0.0.1:{server.server_port}/v1/vaults/{slot}', 'UPASS_TEST_CA':str(tmp/'ca.pem'), 'UPASS_TEST_TOKEN':token, 'NO_PROXY':'127.0.0.1'}
        try:
            subprocess.run(['cargo','test','--locked','--release','--lib','hosted_sync::tests::two_devices_over_https','--','--ignored','--exact'],cwd=ROOT,env=env,check=True)
            subprocess.run(['cargo','test','--locked','--release','-p','upass-cli','service::tests::scoped_tls','--','--ignored','--exact'],cwd=ROOT,env=env,check=True)
        finally:
            server.shutdown()
    with sqlite3.connect(os.environ['UPASS_DB']) as db:
        assert db.execute('SELECT count(*) FROM versions').fetchone()[0] == 3
        assert db.execute('SELECT rev,items,modified>0 FROM vault_stats').fetchone() == (3,2,1)
        for body, in db.execute('SELECT body FROM versions'):
            assert body.startswith(b'UPASS\x02\r\n')
    raw = (tmp/'vaults.db').read_bytes()
    for value in (token.encode(),b'never-on-server-fixture',b'temporary sync test password',b'offline note'):
        assert value not in raw
    print('PASS: two-device HTTPS sync; database contains ciphertext, not test secrets.')
