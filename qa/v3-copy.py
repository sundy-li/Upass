"""Run the native migration flow using only an isolated synthetic v2 library."""
import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = bytes.fromhex('5550415353020d0a000102030405060708090a0b0c0d0e0f000102030405060708090a0b4d0889aff062b1329beb81c6c45784bd18ab6e592fa11892ccb46d3fda54cdc39299d709365e953fc5cb2ee9bc8b15ae808022')
with tempfile.TemporaryDirectory() as tmp, tempfile.NamedTemporaryFile(dir=ROOT,suffix='.test.tsx') as suite:
    root = Path(tmp)
    source = root / 'personal.upass'
    source.write_bytes(FIXTURE)
    (root / 'sync-state.json').write_text('{}')
    suite.write((ROOT / 'qa/v3-copy.test.template').read_bytes())
    suite.flush()
    subprocess.run(['nsh','test',Path(suite.name).name,'--target','macos'], cwd=ROOT,
                   env=dict(os.environ, UPASS_QA_ROOT=tmp), check=True)
    assert source.read_bytes() == FIXTURE
    dest = root / 'vaults' / 'V3 QA'
    assert (dest / 'personal.upass').read_bytes().startswith(b'UPASS\x03\r\n')
    assert not (dest / 'sync-state.json').exists()
