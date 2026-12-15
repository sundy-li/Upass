"""Upass Sync v1: a private, provisioned slot per vault. WSGI entry: sync:app."""
import argparse
import hashlib
import hmac
import os
import re
import secrets
import sqlite3
from contextlib import closing

MAX = 16 * 1024 * 1024
KEEP = 16
MAGIC = (b'UPASS\x01\r\n', b'UPASS\x02\r\n', b'UPASS\x03\r\n')
SLOT = re.compile(r'/v1/vaults/([0-9a-f]{32})\Z')
os.umask(0o077)


def connect():
    return sqlite3.connect(os.environ.get('UPASS_DB', '/data/sync.db'), timeout=10)


def provision(slot=None):
    """Local admin only. Rotate a compromised token without changing the vault."""
    token = secrets.token_hex(32)
    digest = hashlib.sha256(token.encode()).digest()
    with closing(connect()) as db, db:
        db.execute('CREATE TABLE IF NOT EXISTS slots(id TEXT PRIMARY KEY, auth BLOB NOT NULL, head INTEGER NOT NULL DEFAULT 0)')
        db.execute('CREATE TABLE IF NOT EXISTS versions(slot TEXT, rev INTEGER, body BLOB NOT NULL, PRIMARY KEY(slot,rev))')
        if slot is None:
            slot = secrets.token_hex(16)
            db.execute('INSERT INTO slots(id,auth) VALUES(?,?)', (slot, digest))
        elif not db.execute('UPDATE slots SET auth=? WHERE id=?', (digest, slot)).rowcount:
            raise ValueError('Unknown vault ID')
    return slot, token


def app(env, start):
    def reply(status, body=b'', rev=None):
        headers = [('Content-Type', 'application/octet-stream'), ('Content-Length', str(len(body))), ('Cache-Control', 'no-store')]
        if rev is not None:
            headers.append(('ETag', f'"{rev}"'))
        start(status, headers)
        return [body]

    path = SLOT.fullmatch(env['PATH_INFO'])
    auth = re.fullmatch(r'Bearer ([0-9a-f]{64})', env.get('HTTP_AUTHORIZATION', ''))
    if not path or not auth or env.get('QUERY_STRING'):
        return reply('404 Not Found')
    slot = path[1]
    digest = hashlib.sha256(auth[1].encode()).digest()
    with closing(connect()) as db, db:
        def authorized():
            row = db.execute('SELECT auth FROM slots WHERE id=?', (slot,)).fetchone()
            return hmac.compare_digest(row[0] if row else bytes(32), digest) and row is not None

        if not authorized():
            return reply('404 Not Found')
        method = env['REQUEST_METHOD']
        if method == 'GET':
            row = db.execute('SELECT rev,body FROM versions WHERE slot=? ORDER BY rev DESC LIMIT 1', (slot,)).fetchone()
            return reply('200 OK', row[1], row[0]) if row else reply('204 No Content', rev=0)
        if method != 'PUT':
            return reply('405 Method Not Allowed')
        parent = re.fullmatch(r'"(0|[1-9][0-9]{0,17})"', env.get('HTTP_IF_MATCH', ''))
        if not parent:
            return reply('428 Precondition Required')
        if env.get('CONTENT_TYPE') != 'application/octet-stream':
            return reply('415 Unsupported Media Type')
        length = env.get('CONTENT_LENGTH', '')
        if not re.fullmatch('[0-9]{1,9}', length) or not 52 <= int(length) <= MAX:
            return reply('413 Content Too Large')
        body = env['wsgi.input'].read(int(length))
        if (len(body) != int(length) or not body.startswith(MAGIC)
                or (body.startswith(MAGIC[2]) and len(body) < 112)):
            return reply('400 Bad Request')
        # Serialize writers across processes. Recheck authorization after reading the body.
        db.execute('BEGIN IMMEDIATE')
        if not authorized():
            return reply('404 Not Found')
        rev = int(parent[1]) + 1
        if not db.execute('UPDATE slots SET head=? WHERE id=? AND head=?', (rev, slot, rev-1)).rowcount:
            return reply('409 Conflict')
        if rev > 1:
            salt, = db.execute('SELECT substr(body,9,16) FROM versions WHERE slot=? AND rev=?', (slot, rev-1)).fetchone()
            if body[8:24] != salt:
                db.rollback()
                return reply('409 Conflict')
        db.execute('INSERT INTO versions VALUES(?,?,?)', (slot, rev, body))
        db.execute('DELETE FROM versions WHERE slot=? AND rev<=?', (slot, rev-KEEP))
        db.commit()
        return reply('204 No Content', rev=rev)


if __name__ == '__main__':
    cli = argparse.ArgumentParser(description='Create a vault slot, or replace its token.')
    cli.add_argument('--rotate', metavar='VAULT_ID')
    args = cli.parse_args()
    slot, token = provision(args.rotate)
    print(f'Vault path: /v1/vaults/{slot}\nSync token (store privately): {token}')
