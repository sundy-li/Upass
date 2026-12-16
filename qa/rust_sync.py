"""Loopback adapter for existing Python QA harnesses, never used in production."""
import atexit, http.client, os, socket, subprocess, time
from pathlib import Path
root = Path(__file__).resolve().parents[1]
subprocess.run(['cargo','build','--locked','--release','-p','upass-cli'],cwd=root,check=True)
binary = root/'target/release/upass'
backend = None

def admin(*args):
    assert 'UPASS_DB' in os.environ
    return subprocess.check_output([binary,'server',*args],text=True).strip()

def provision():
    return admin('--provision').split('/v1/vaults/')[1].split('#token=')

def service_admin(grant=None,revoke=None):
    if revoke:
        return admin('--service-revoke',revoke)
    path = Path(os.environ['UPASS_DB']).with_suffix('.grant')
    path.write_bytes(grant)
    return admin('--service-grant',path).split(': ')[1]

def app(env,start):
    global backend,port
    if backend is None:
        assert 'UPASS_DB' in os.environ
        with socket.socket() as sock:
            sock.bind(('127.0.0.1',0)); port=sock.getsockname()[1]
        backend=subprocess.Popen([binary,'server','--no-admin','--bind',f'127.0.0.1:{port}'])
        atexit.register(backend.wait); atexit.register(backend.terminate)
        for _ in range(100):
            if backend.poll() is not None: raise RuntimeError('Rust service failed')
            try:
                socket.create_connection(('127.0.0.1',port),timeout=1).close(); break
            except OSError: time.sleep(.02)
    headers={k[5:].replace('_','-'):v for k,v in env.items() if k in ('HTTP_AUTHORIZATION','HTTP_IF_MATCH','HTTP_IF_NONE_MATCH','HTTP_X_UPASS_ITEMS','HTTP_X_UPASS_REVISION')}
    if env.get('CONTENT_TYPE'): headers['Content-Type']=env['CONTENT_TYPE']
    if os.getenv('UPASS_TEST_LEGACY_FIRST') and headers.get('IF-MATCH') == '"0"':
        headers.pop('X-UPASS-ITEMS', None)
    size=int(env.get('CONTENT_LENGTH') or 0)
    c=http.client.HTTPConnection('127.0.0.1',port,timeout=15)
    try:
        c.request(env['REQUEST_METHOD'],env['PATH_INFO'],env['wsgi.input'].read(size) if size else None,headers)
        r=c.getresponse(); start(f'{r.status} {r.reason}',[(k,v) for k,v in r.getheaders() if k.lower() not in ('connection','transfer-encoding')]); return [r.read()]
    finally: c.close()
