import io
import os
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from unittest.mock import patch

from sync import KEEP, MAX, app, connect, provision


def snapshot(n, salt=b'x'):
    # Opaque fixtures, not real secrets. Native TLS integration exercises actual AEAD.
    return b'UPASS\x02\r\n' + salt*16 + bytes([n])*48


class Server(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        env = patch.dict(os.environ, UPASS_DB=os.path.join(tmp.name, 'vault.db'))
        env.start(); self.addCleanup(env.stop)
        self.slot, self.token = provision()

    def request(self, method='GET', body=b'', parent=0, **extra):
        headers = []
        env = dict(REQUEST_METHOD=method, PATH_INFO='/v1/vaults/'+self.slot,
                   CONTENT_LENGTH=str(len(body)), CONTENT_TYPE='application/octet-stream',
                   HTTP_IF_MATCH=f'"{parent}"', HTTP_AUTHORIZATION='Bearer '+self.token,
                   **{'wsgi.input': io.BytesIO(body)})
        data, = app(env | extra, lambda s,h: headers.extend([int(s[:3]), dict(h)]))
        return headers[0], headers[1].get('ETag'), data

    def test_v3_snapshot_boundary(self):
        body = b'UPASS\x03\r\n' + b'x' * 104
        self.assertEqual(self.request('PUT', body[:-1])[0], 400)
        self.assertEqual(self.request('PUT', body)[0], 204)
        self.assertEqual(self.request(), (200, '"1"', body))

    def test_scoped_auth_rotation_and_invalid_payloads(self):
        self.assertEqual(self.request(), (204,'"0"',b''))
        other, _ = provision()
        for method in ['GET','PUT']:
            self.assertEqual(self.request(method,PATH_INFO='/v1/vaults/'+other)[0],404)
            self.assertEqual(self.request(method,HTTP_AUTHORIZATION='')[0],404)
        for kwargs, status in [({'body':b'x'*100},400),({'CONTENT_LENGTH':str(MAX+1)},413),({'CONTENT_TYPE':'application/json'},415),({'HTTP_IF_MATCH':''},428)]:
            self.assertEqual(self.request('PUT',**({'body':snapshot(1)}|kwargs))[0],status)
        self.assertEqual(self.request('PUT',snapshot(1))[0],204)
        _, new = provision(self.slot)
        self.assertEqual(self.request()[0],404)
        self.token = new
        self.assertEqual(self.request(),(200,'"1"',snapshot(1)))
        self.assertEqual(self.request('PUT',snapshot(2,b'y'),1)[0],409)
        self.assertEqual(self.request(),(200,'"1"',snapshot(1)))

    def test_concurrent_writers_and_bounded_history(self):
        with ThreadPoolExecutor(max_workers=2) as pool:
            replies = list(pool.map(lambda n: self.request('PUT',snapshot(n))[0], [1,2]))
        self.assertEqual(sorted(replies),[204,409])
        for rev in range(1,KEEP+2):
            self.assertEqual(self.request('PUT',snapshot(rev),rev)[0],204)
        with closing(connect()) as db:
            self.assertEqual(db.execute('SELECT count(*) FROM versions').fetchone()[0],KEEP)
        self.assertEqual(self.request(),(200,f'"{KEEP+2}"',snapshot(KEEP+1)))
