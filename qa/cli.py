"""macOS: uv run --with argon2-cffi --with cryptography --with pexpect python qa/cli.py
Tests the shipped binary with a synthetic independently encrypted vault; no live HOME or credentials.
"""
import hashlib
import json
import os
import plistlib
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile

import pexpect
from argon2.low_level import hash_secret_raw, Type
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT/'server'))
from rust_sync import service_admin, app

CLI = str((ROOT/'dist/Upass-0.1.9/upass').resolve())
with tempfile.TemporaryDirectory() as d:
    tmp = Path(d)
    env = os.environ | {'HOME': d}
    folder = tmp/'Library/Application Support/Upass'
    folder.mkdir(parents=True)
    password, secret = 'synthetic main passphrase', 'fixture-only-value'
    entry = dict(id=123,automation=dict.fromkeys(['password'], 'shareable'),kind='Login',title='Sample',account='qa',secret=secret,extra='',otp='',tags='',notes='',favorite=False,trashed=False,updated=1)
    salt, nonce = os.urandom(16), os.urandom(12)
    key = hash_secret_raw(password.encode(), salt, 3, 65536, 1, 32, Type.ID)
    hdr = b'UPASS\x02\r\n' + salt + nonce
    (folder/'personal.upass').write_bytes(hdr + AESGCM(key).encrypt(nonce,json.dumps({'entries':[entry]}).encode(),hdr))
    def interactive(args, code=0, pw=password):
        with pexpect.spawn(CLI, args, env=env, encoding='utf-8', timeout=15) as p:
            p.expect_exact('Upass master password: '); assert secret not in p.before; p.sendline(pw); p.expect(pexpect.EOF); output=p.before;p.close()
            assert p.exitstatus==code and pw not in output and secret not in output
            return output
    assert json.loads(interactive(['list']))==[['123','Sample']]
    field='FIXTURE=upass://123/password'
    argv=['run','--standalone','--env',field,'--','/bin/sh','-c','test "$FIXTURE" = fixture-only-value && exit 42']
    interactive(argv,42);interactive(argv,1,'incorrect fixture')
    denied=subprocess.run([CLI,*argv],env=env,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,start_new_session=True)
    assert denied.returncode==1
    corpus=tmp/'hashes';corpus.write_text(hashlib.sha1(secret.encode()).hexdigest()+':1\r\n')
    assert json.loads(interactive(['audit','--pwned',str(corpus)]))==[['123','Sample']]
    # Project migration only against isolated synthetic files. Never inspect the worktree's own env files.
    project = tmp/'project'; project.mkdir(); source = project/'.env.local'
    source.write_bytes(b'# fixture\r\nTEST_KEY="fixture-only-value" # kept\r\nSECOND=upass://123/password')
    original = source.read_bytes(); before = (folder/'personal.upass').read_bytes()
    wf=project/'.github/workflows'; wf.mkdir(parents=True); (wf/'ci.yml').write_text('env: ${{ secrets.CI_TEST }}\n')
    subprocess.run(['/usr/bin/git','init','-q',project],check=True)
    subprocess.run(['/usr/bin/git','-C',project,'add','--','.env.local'],check=True)
    (project/'.gitignore').write_text('.env.ignored\n'); (project/'.env.ignored').write_text('IGNORED=x\n')
    def batch(args, rc=0):
        p=subprocess.run([CLI,*args],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,start_new_session=True)
        assert p.returncode==rc and secret not in p.stdout+p.stderr
        return p.stdout
    report=json.loads(batch(['status',str(project)])); files={f['file']:f for f in report['files']}
    assert files['.env.local']['git']=='tracked' and files['.env.local']['variables']=={'SECOND':'reference-unverified','TEST_KEY':'literal'}
    assert files['.env.ignored']['git']=='ignored' and files['.github/workflows/ci.yml']['workflow_secret_references']==['CI_TEST']
    # Previously tracked and subsequently ignored is still a rotation warning.
    old=project/'.env.old'; old.write_text('OLD=synthetic\n'); subprocess.run(['/usr/bin/git','-C',project,'add','--','.env.old'],check=True)
    subprocess.run(['/usr/bin/git','-C',project,'-c','user.name=QA','-c','user.email=qa@example.invalid','-c','commit.gpgsign=false','-c','core.hooksPath=/dev/null','commit','-qm','fixture'],check=True)
    subprocess.run(['/usr/bin/git','-C',project,'rm','--cached','-q','--','.env.old'],check=True)
    assert next(f for f in json.loads(batch(['scan',str(project)]))['files'] if f['file']=='.env.old')['git']=='previously-tracked'
    assert 'Preview only' in batch(['migrate',str(source)])
    interactive(['migrate',str(source),'--apply'],1,'incorrect fixture')
    batch(['run','--standalone','--env-file',str(source),'--','/usr/bin/true'],1)
    assert source.read_bytes()==original and (folder/'personal.upass').read_bytes()==before
    if os.geteuid()!=0:
        folder.chmod(0o500)
        try: interactive(['migrate',str(source),'--apply'],1)
        finally: folder.chmod(0o700)
        assert source.read_bytes()==original and (folder/'personal.upass').read_bytes()==before
    interactive(['migrate',str(source),'--apply']); migrated=source.read_bytes(); assert secret.encode() not in migrated and migrated.startswith(b'# fixture\r\nTEST_KEY="upass://') and migrated.endswith(b'/custom/TEST_KEY" # kept\r\nSECOND=upass://123/password')
    assert source.stat().st_mode & 0o077==0 and 'No literals' in batch(['migrate',str(source),'--apply'])
    assert len(json.loads(interactive(['list'])))==2
    interactive(['run','--standalone','--env-file',str(source),'--','/bin/sh','-c','test "$TEST_KEY" = "$SECOND" && exit 42'],42)
    # Simulate an editor saving a new value while authentication is pending.
    source.write_text('A=first\n')
    with pexpect.spawn(CLI,['migrate',str(source),'--apply'],env=env,encoding='utf-8',timeout=15) as p:
        p.expect_exact('Upass master password: ')
        source.write_text('A=edited\n')
        p.sendline(password)
        p.expect_exact('Vault saved, but source file not replaced.')
        p.expect(pexpect.EOF); p.close(); assert p.exitstatus==1
    assert source.read_text()=='A=edited\n'
    for bad in ['A=x\nA=y','A=$(date)','A=abc#def','A="line\nOTHER=value"','UPASS_RESERVED=value']:
        source.write_text(bad); batch(['migrate',str(source),'--apply'],1); assert source.read_text()==bad
    link=project/'.env.link'; link.symlink_to(source); batch(['migrate',str(link),'--apply'],1); assert link.is_symlink()
    print('PASS: project inventory, Git tracking, preview, failed authentication, reference migration, no-op retry and env-file execution.')
    grant,token,receipt=tmp/'grant.json',tmp/'ci.token',tmp/'checks.upreceipt'
    issue=['service','issue','https://demo.invalid/v1/service',str(grant),str(token),'--env',field,'--receipt',str(receipt)]
    interactive(issue); check=['service','check',str(receipt)]
    report=json.loads(interactive(check)); assert report==dict(grant_id=json.loads(grant.read_text())['id'],fields={'FIXTURE':'unchanged'},server_checked=False)
    assert receipt.stat().st_mode & 0o077==0 and secret.encode() not in receipt.read_bytes()
    saved=(folder/'personal.upass').read_bytes()
    for state,entries in [('changed',[entry|dict(secret='rotated-fixture')]),('unavailable',[])]:
        new_nonce=os.urandom(12); header=hdr[:24]+new_nonce
        (folder/'personal.upass').write_bytes(header+AESGCM(key).encrypt(new_nonce,json.dumps({'entries':entries}).encode(),header))
        assert json.loads(interactive(check,2))['fields']=={'FIXTURE':state}
    (folder/'personal.upass').write_bytes(saved)
    damaged=tmp/'invalid.receipt'; damaged.write_bytes(receipt.read_bytes()[:-1]+bytes([receipt.read_bytes()[-1]^1])); interactive(['service','check',str(damaged)],1)
    print('PASS: offline encrypted receipt (unchanged, changed, unavailable, tamper rejection).')
    assert token.stat().st_mode & 0o077==0
    ver,url,auth,opening=token.read_text().split('.'); assert ver=='usa1' and auth not in grant.read_text() and opening not in grant.read_text()
    os.environ['UPASS_DB']=str(tmp/'db'); grant_id=service_admin(grant.read_bytes())
    def get():
        status=[]; data,=app(dict(PATH_INFO='/v1/service',REQUEST_METHOD='GET',HTTP_AUTHORIZATION='Bearer '+auth),lambda s,h:status.append(s))
        return int(status[0][:3]),data
    status,data=get(); assert status==200
    plain=AESGCM(bytes.fromhex(opening)).decrypt(data[:12],data[12:],None)
    assert json.loads(plain)==[['upass://123/password',secret]]
    service_admin(revoke=grant_id);assert get()[0]==404
    # The CLI is a listening socket, the desktop connects. Verify the kernel peer token in this direction.
    # Isolate the mock desktop and both runs from the installed app. No credential is requested or sent.
    kit=tmp/'kit';appdir=kit/'Upass.app/Contents';exe=appdir/'MacOS/Upass';exe.parent.mkdir(parents=True)
    shutil.copy2(CLI,kit/'upass');plist=plistlib.loads((Path(CLI).parent/'Upass.app/Contents/Info.plist').read_bytes()); expected=plist['UpassCLIHash']
    subprocess.run(['xcrun','swiftc','-parse-as-library','-target','arm64-apple-macos14.0',str(ROOT/'qa/cli-peer.swift'),str(ROOT/'native/biometry.swift'),'-o',exe],check=True)
    for digest,rc in [(expected,0),('0'*40,1)]:
        (appdir/'Info.plist').write_bytes(plistlib.dumps(dict(CFBundleExecutable='Upass',CFBundleIdentifier='test.upass.fixture',UpassCLIHash=digest)))
        with subprocess.Popen([kit/'upass','run','--env',field,'--','/usr/bin/true'],env=env,stderr=subprocess.PIPE,text=True) as client:
            assert 'approval code' in client.stderr.readline() and 'Waiting' in client.stderr.readline()
            assert subprocess.run([exe],env=env,timeout=5).returncode==rc
            assert client.wait(timeout=5)!=0  # probe did not authorize a release
    (appdir/'Info.plist').write_bytes(plistlib.dumps(dict(CFBundleExecutable='Upass',CFBundleIdentifier='test.upass.fixture',UpassCLIHash=expected)))
    check='test "$OPENAI_BASE_URL" = http://127.0.0.1:12345/v1 && test "$OPENAI_API_KEY" = '+('a'*64)+' && test -z "$UPASS_QA_PRIVATE" && test -z "$UPASS_SERVICE_ACCOUNT_TOKEN"'
    with subprocess.Popen([kit/'upass','proxy','openai','--key','upass://123/password','--','/bin/sh','-c',check],cwd=tmp,env=env|{'UPASS_QA_PRIVATE':'fixture','UPASS_SERVICE_ACCOUNT_TOKEN':'fixture','OPENAI_API_KEY':'old-fixture'},stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True) as client:
        assert 'approval code' in client.stderr.readline() and 'Waiting' in client.stderr.readline()
        subprocess.run([exe,'proxy-fixture'],env=env,check=True,timeout=5)
        assert client.communicate(timeout=5)==('','') and client.returncode==0
    print('PASS: shipped proxy CLI requested scoped grant, launched with loopback URL and fixture token only; no inherited credentials or secret output.')
    print('PASS: signed CLI peer accepted, mismatched hash rejected; neither run released a secret.')
    print('PASS: shipped list, non-echoing TTY unlock, wrong/no authentication, command exit, audit, scoped grant and revocation.')
