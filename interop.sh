#!/bin/bash
# F01 acceptance criterion: interoperability verified by hash.
# Resolved from the script location, not from an absolute path: the one that
# used to be here belonged to the container this was written in, and exists
# neither in CI nor in a plain clone. Override it with ARCA=... bash interop.sh
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ARCA=${ARCA:-$ROOT/target/release/arca}
if [ ! -x "$ARCA" ]; then
  echo "binary not found at $ARCA (build it with: cargo build --release)" >&2
  exit 1
fi
for tool in zip unzip tar gzip 7z xz bzip2 zstd python3; do
  command -v "$tool" >/dev/null 2>&1 || { echo "required tool not found: $tool" >&2; exit 1; }
done
W=$(mktemp -d "${TMPDIR:-/tmp}/arca-interop.XXXXXX") || exit 1
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/src" "$W/out"; cd "$W" || exit 1
OK=0; KO=0
ok(){ printf "  \033[32mOK\033[0m   %s\n" "$1"; OK=$((OK+1)); }
ko(){ printf "  \033[31mFALLO\033[0m %s\n" "$1"; KO=$((KO+1)); }

# Corpus: text, binary, one large file and nested paths
mkdir -p src/a/b/c
head -c 3000000 /usr/share/doc/*/changelog* 2>/dev/null > src/text.txt || head -c 3000000 /dev/urandom > src/text.txt
head -c 5000000 /usr/bin/python3.11 > src/binary.bin 2>/dev/null || head -c 5000000 /dev/urandom > src/binary.bin
head -c 200 /dev/urandom > src/a/b/c/deep.dat
printf 'line\n%.0s' {1..50000} > src/repetitive.txt
REF=$(cd src && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
echo "  corpus: $(du -sh src|cut -f1), reference hash ${REF:0:16}"
echo

echo "A) Arca writes -> system tools read"
for niv in store fast normal best; do
  $ARCA create out/a-$niv.zip src -l $niv >/dev/null 2>&1 || { ko "arca create -l $niv"; continue; }
  unzip -tqq out/a-$niv.zip >/dev/null 2>&1 && ok "unzip -t accepts the zip (-l $niv)" || ko "unzip -t rejects the zip (-l $niv)"
  rm -rf x; mkdir x; unzip -qq out/a-$niv.zip -d x 2>/dev/null
  H=$(cd x/src && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
  [ "$H" = "$REF" ] && ok "unzip returns identical bytes (-l $niv)" || ko "unzip returns different data (-l $niv)"
done
$ARCA create out/a.tar src >/dev/null 2>&1
rm -rf x; mkdir x; tar xf out/a.tar -C x 2>/dev/null
H=$(cd x/src && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "system tar reads Arca's .tar" || ko "system tar fails on Arca's .tar"
$ARCA create out/a.tar.gz src >/dev/null 2>&1
rm -rf x; mkdir x; tar xzf out/a.tar.gz -C x 2>/dev/null
H=$(cd x/src && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "system tar reads Arca's .tar.gz" || ko "system tar fails on Arca's .tar.gz"
7z t out/a-normal.zip >/dev/null 2>&1 && ok "7-Zip verifies Arca's zip" || ko "7-Zip rejects Arca's zip"

echo
echo "B) System tools write -> Arca reads"
zip -qr out/z-def.zip src
zip -qr0 out/z-store.zip src
zip -q9r out/z-9.zip src
tar cf out/t.tar src
tar czf out/t.tar.gz src
for f in z-def z-store z-9; do
  rm -rf y; mkdir y
  $ARCA extract out/$f.zip -o y >/dev/null 2>&1 || { ko "arca extract $f.zip"; continue; }
  H=$(cd y/src && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
  [ "$H" = "$REF" ] && ok "Arca extracts zip($f) without losing a byte" || ko "Arca mis-extracts $f.zip"
done
for f in t.tar t.tar.gz; do
  rm -rf y; mkdir y
  $ARCA extract out/$f -o y >/dev/null 2>&1 || { ko "arca extract $f"; continue; }
  H=$(cd y/src && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
  [ "$H" = "$REF" ] && ok "Arca extracts tar's $f without losing a byte" || ko "Arca mis-extracts $f"
done
# Names past ustar's 100 bytes, in both ways tar spells them, archived from
# inside the folder so every name starts with ./ as GitHub release tarballs
# do, and a .tar.gz split across two gzip members as pigz writes them.
LONG="long/$(printf 'd%.0s' {1..120})/$(printf 'e%.0s' {1..90})"
mkdir -p "$LONG" && cp -r src "$LONG/"
LREF=$(cd long && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
tar --format=gnu -czf out/long-gnu.tar.gz -C long .
tar --format=pax -czf out/long-pax.tar.gz -C long .
tar --format=gnu -cf out/long.tar -C long .
head -c 4096 out/long.tar | gzip -c > out/long-split.tar.gz
tail -c +4097 out/long.tar | gzip -c >> out/long-split.tar.gz
for f in long-gnu long-pax long-split; do
  rm -rf y; mkdir y
  $ARCA extract out/$f.tar.gz -o y >/dev/null 2>&1 || { ko "arca extract $f.tar.gz"; continue; }
  H=$(cd y && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
  [ "$H" = "$LREF" ] && ok "Arca extracts $f.tar.gz with its long names" || ko "Arca mis-extracts $f.tar.gz"
done
rm -rf long
# A program in a tarball comes out runnable, and a plain file does not.
mkdir -p perm && printf '#!/bin/sh\necho ok\n' > perm/run.sh && echo data > perm/plain.txt
chmod 755 perm/run.sh && chmod 644 perm/plain.txt
tar czf out/perm.tar.gz perm && rm -rf perm y && mkdir y
$ARCA extract out/perm.tar.gz -o y >/dev/null 2>&1
[ -x y/perm/run.sh ] && [ ! -x y/perm/plain.txt ] && [ "$(y/perm/run.sh)" = ok ] &&
  ok "Arca keeps the execute bit of a tar's program" || ko "Arca loses or invents execute bits"
# And the other way: a tarball Arca makes keeps it for tar to restore.
rm -rf z && mkdir z && mv y/perm . && $ARCA create out/arca-perm.tar.gz perm >/dev/null 2>&1
tar xzf out/arca-perm.tar.gz -C z 2>/dev/null
[ -x z/perm/run.sh ] && [ ! -x z/perm/plain.txt ] &&
  ok "Arca's .tar.gz keeps the execute bit for tar" || ko "Arca's .tar.gz loses execute bits"
rm -rf perm z
7z a -tzip -mx5 out/s7.zip src >/dev/null 2>&1
rm -rf y; mkdir y; $ARCA extract out/s7.zip -o y >/dev/null 2>&1
H=$(cd y/src && find . -type f|sort|xargs sha256sum|sha256sum|cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "Arca reads the zip created by 7-Zip" || ko "Arca fails on 7-Zip's zip"

echo
echo "C) AES-256, both directions"
# ASCII on purpose: Git Bash mangles a non-ASCII argument on its way to a
# native .exe, and 7-Zip cannot even create the archive. That is the shell, not
# the format, so the non-ASCII case is covered by a Rust test instead.
PW='una clave con espacios'
$ARCA create out/enc.zip src -p "$PW" >/dev/null 2>&1
7z t -p"$PW" out/enc.zip >/dev/null 2>&1 && ok "7-Zip verifies Arca's encrypted zip" || ko "7-Zip rejects Arca's encrypted zip"
7z t -p"wrong" out/enc.zip >/dev/null 2>&1 && ko "7-Zip accepts a wrong password" || ok "7-Zip rejects the wrong password"
rm -rf y; mkdir y
7z x -y -p"$PW" -o"y" out/enc.zip >/dev/null 2>&1
H=$(cd y/src && find . -type f|sort|xargs sha256sum|sha256sum|cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "7-Zip decrypts Arca's zip without losing a byte" || ko "7-Zip mis-decrypts Arca's zip"

7z a -tzip -mem=AES256 -p"$PW" out/enc7.zip src >/dev/null 2>&1
rm -rf y; mkdir y
$ARCA extract out/enc7.zip -o y -p "$PW" >/dev/null 2>&1
H=$(cd y/src && find . -type f|sort|xargs sha256sum|sha256sum|cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "Arca decrypts 7-Zip's AES-256 zip" || ko "Arca fails on 7-Zip's AES-256 zip"
$ARCA test out/enc.zip -p "wrong" >/dev/null 2>&1 && ko "Arca accepts a wrong password" || ok "Arca rejects the wrong password"
$ARCA test out/enc.zip >/dev/null 2>&1 && ko "Arca extracts without the password" || ok "Arca asks for the password"
# A flipped byte in the ciphertext must fail the HMAC, not come out as content.
# Halfway through, not at a fixed offset: folder entries come first and their
# headers are never read, so a fixed offset can miss every file.
cp out/enc.zip out/enc-bad.zip
printf '\x5A' | dd of=out/enc-bad.zip bs=1 seek=$(($(wc -c < out/enc.zip) / 2)) conv=notrunc 2>/dev/null
$ARCA test out/enc-bad.zip -p "$PW" >/dev/null 2>&1 && ko "altered ciphertext went unnoticed" || ok "altered ciphertext fails its authentication code"

echo
echo "D) Adding and removing the password of an existing archive"
cp out/enc.zip out/off.zip
$ARCA password out/off.zip -p "$PW" >/dev/null 2>&1
7z t out/off.zip >/dev/null 2>&1 && ok "7-Zip opens it with no password at all" || ko "7-Zip still asks for a password"
rm -rf y; mkdir y
7z x -y -o"y" out/off.zip >/dev/null 2>&1
H=$(cd y/src && find . -type f|sort|xargs sha256sum|sha256sum|cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "taking the password off keeps every byte" || ko "content changed when the password came off"

# The same, starting from an archive 7-Zip encrypted.
cp out/enc7.zip out/off7.zip
$ARCA password out/off7.zip -p "$PW" >/dev/null 2>&1
rm -rf y; mkdir y
$ARCA extract out/off7.zip -o y >/dev/null 2>&1
H=$(cd y/src && find . -type f|sort|xargs sha256sum|sha256sum|cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "the password comes off a 7-Zip archive too" || ko "7-Zip archive broke when the password came off"

# And back on, on an archive that never had one.
cp out/a-normal.zip out/on.zip
$ARCA password out/on.zip --new "$PW" >/dev/null 2>&1
7z t out/on.zip >/dev/null 2>&1 && ko "it opened without the password that was just set" || ok "without the password it no longer opens"
rm -rf y; mkdir y
7z x -y -p"$PW" -o"y" out/on.zip >/dev/null 2>&1
H=$(cd y/src && find . -type f|sort|xargs sha256sum|sha256sum|cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "7-Zip opens what Arca has just encrypted" || ko "7-Zip cannot read the archive Arca encrypted"

# The archive is the only copy of the data. A wrong password must not touch it.
cp out/enc.zip out/keep.zip
BEFORE=$(sha256sum out/keep.zip | cut -d' ' -f1)
$ARCA password out/keep.zip -p "not the password" >/dev/null 2>&1
AFTER=$(sha256sum out/keep.zip | cut -d' ' -f1)
[ "$BEFORE" = "$AFTER" ] && ok "a wrong password leaves the archive untouched" || ko "THE ARCHIVE WAS DAMAGED BY A WRONG PASSWORD"
ls out/*.arca-new >/dev/null 2>&1 && ko "a half written temporary file was left behind" || ok "no temporary file left behind"

echo
echo "E) Corruption detection"
cp out/a-normal.zip out/corrupt.zip
printf '\xDE\xAD' | dd of=out/corrupt.zip bs=1 seek=$(($(wc -c < out/a-normal.zip) / 2)) conv=notrunc 2>/dev/null
$ARCA test out/corrupt.zip >/dev/null 2>&1 && ko "corrupt zip not detected" || ok "corruption detected, exits with an error"
$ARCA test out/a-normal.zip >/dev/null 2>&1 && ok "accepts the intact archive" || ko "rejects a valid archive"

echo
echo "F) Security: Zip Slip"
# Built and checked relative to the working directory, both here and in the
# entry name. Anchored at /tmp this tested nothing on Windows: Git Bash puts
# /tmp under AppData while a native python3 reads it as C:\tmp, so the fixture
# was never written, the extraction failed for want of a file, no escaped file
# appeared, and a security control reported a pass having run nothing. An
# escape one level up lands somewhere both platforms can name.
python3 - <<'PY'
import zipfile
z = zipfile.ZipFile('out/slip.zip', 'w')
z.writestr('../PWNED', 'malicious')
z.close()
PY
if [ ! -s out/slip.zip ]; then
  ko "the zip slip archive was not built, this control tested nothing"
else
  rm -rf y; mkdir y
  $ARCA extract out/slip.zip -o y >/dev/null 2>&1 && ko "extracted an archive that escapes the destination" || ok "rejects the path escaping the destination"
  # Beside the destination and not inside it, which is where the entry aimed.
  if [ -f PWNED ]; then ko "WROTE OUTSIDE THE DESTINATION"; rm -f PWNED; else ok "nothing was written outside the destination"; fi
fi

echo
echo "G) 7z: Arca writes, 7-Zip verifies and extracts"
python3 - "$ARCA" <<'PY'
import sys
from pathlib import Path
root = Path('src7')
(root / 'nested' / 'empty-dir').mkdir(parents=True)
(root / 'empty').touch()
(root / 'first.txt').write_bytes(b'first solid contents\n' * 2000)
(root / 'second.txt').write_bytes(b'second solid contents\n' * 2000)
(root / 'nested' / '\u00f1-\U0001f680.txt').write_bytes(bytes(range(256)) * 16)
# Executables go in a block of their own behind the BCJ filter, so 7-Zip has
# to undo that filter too; the program is the binary under test, the library
# made-up x86 calls.
(root / 'bin').mkdir()
(root / 'bin' / 'arca.exe').write_bytes(Path(sys.argv[1]).read_bytes())
calls = bytearray()
for i in range(40000):
    calls += b'\xe8' + ((0x1000 + 16 * i - len(calls)) & 0xffffffff).to_bytes(4, 'little') + b'\x48\x89\xc7\x90'
(root / 'bin' / 'helper.dll').write_bytes(bytes(calls))
PY
compare_trees() {
  python3 - "$1" "$2" <<'PY'
from pathlib import Path
import sys
def tree(name):
    root = Path(name)
    if not root.is_dir():
        raise RuntimeError(f'missing extracted directory: {root}')
    return {str(p.relative_to(root)): None if p.is_dir() else p.read_bytes()
            for p in root.rglob('*')}
sys.exit(0 if tree(sys.argv[1]) == tree(sys.argv[2]) else 1)
PY
}
unchanged_wrong_password() {
  # Check contents, directory entries and mtimes, not just whether extraction failed.
  python3 - "$ARCA" "$1" <<'PY'
from pathlib import Path
import subprocess
import sys
import tempfile

def snapshot(root):
    return {str(p.relative_to(root)): (p.stat().st_mtime_ns, None if p.is_dir() else p.read_bytes())
            for p in [root, *root.rglob('*')]}

with tempfile.TemporaryDirectory(dir='.') as room:
    root = Path(room)
    dest = root / 'existing'
    (dest / 'src7').mkdir(parents=True)
    (dest / 'src7' / 'first.txt').write_bytes(b'keep this file')
    (dest / 'src7' / 'empty').write_bytes(b'do not truncate')
    for policy in ['overwrite', 'skip', 'rename']:
        for output in [dest, root / 'absent' / 'nested']:
            before = snapshot(root)
            result = subprocess.run([sys.argv[1], 'extract', sys.argv[2], '-p', 'wrong',
                                     '-o', str(output), '--on-conflict', policy], capture_output=True)
            assert result.returncode == 1, result
            assert b'password' in result.stderr.lower(), result.stderr
            assert snapshot(root) == before, 'destination changed after wrong password'
PY
}

for mode in plain visible hidden; do
  arca_pw=(); seven_pw=(); hide=()
  if [ "$mode" != plain ]; then arca_pw=(-p "$PW"); seven_pw=("-p$PW"); fi
  if [ "$mode" = hidden ]; then hide=(--hide-names); fi
  for level in store fast normal best; do
    archive="out/arca-$mode-$level.7z"
    if ! "$ARCA" create "$archive" src7 -l "$level" "${arca_pw[@]}" "${hide[@]}" >/dev/null 2>&1; then
      ko "Arca creates 7z ($mode, $level)"; continue
    fi
    7z t "$archive" "${seven_pw[@]}" </dev/null >/dev/null 2>&1 && ok "7-Zip verifies Arca 7z ($mode, $level)" || ko "7-Zip rejects Arca 7z ($mode, $level)"
    rm -rf x7
    if 7z x -y -ox7 "$archive" "${seven_pw[@]}" </dev/null >/dev/null 2>&1 && compare_trees src7 x7/src7; then
      ok "7-Zip extracts identical bytes and empty directories ($mode, $level)"
    else
      ko "7-Zip extraction differs ($mode, $level)"
    fi
    if [ "$mode" != plain ]; then
      unchanged_wrong_password "$archive" && ok "wrong password leaves destinations untouched ($mode, $level)" || ko "wrong password touched destinations ($mode, $level)"
    fi
  done
done

echo
echo "H) 7z: external solid and mixed encrypted/plain archives"
for mode in plain visible hidden; do
  arca_pw=(); seven_pw=(); hide=()
  if [ "$mode" != plain ]; then arca_pw=(-p "$PW"); seven_pw=("-p$PW"); fi
  if [ "$mode" = hidden ]; then hide=(-mhe=on); fi
  archive="out/seven-$mode.7z"
  if ! 7z a -t7z -m0=LZMA2 -ms=on "$archive" src7 "${seven_pw[@]}" "${hide[@]}" </dev/null >/dev/null 2>&1; then
    ko "7-Zip creates solid $mode archive"; continue
  fi
  7z l -slt "$archive" "${seven_pw[@]}" </dev/null | grep -q 'Solid = +' && ok "external $mode input is actually solid" || ko "external $mode input is not solid"
  7z t "$archive" "${seven_pw[@]}" </dev/null >/dev/null 2>&1 && ok "7-Zip verifies external $mode input" || ko "external $mode fixture is invalid"
  "$ARCA" list "$archive" "${arca_pw[@]}" >/dev/null 2>&1 && ok "Arca lists external $mode input" || ko "Arca cannot list external $mode input"
  "$ARCA" test "$archive" "${arca_pw[@]}" >/dev/null 2>&1 && ok "Arca tests external $mode input" || ko "Arca cannot test external $mode input"
  rm -rf y7
  if "$ARCA" extract "$archive" -o y7 "${arca_pw[@]}" >/dev/null 2>&1 && compare_trees src7 y7/src7; then
    ok "Arca extracts identical solid bytes and Unicode paths ($mode)"
  else
    ko "Arca solid extraction differs ($mode)"
  fi
  if [ "$mode" = hidden ]; then
    "$ARCA" list "$archive" >/dev/null 2>&1 && ko "hidden names visible without password" || ok "hidden names require password"
  else
    "$ARCA" list "$archive" >/dev/null 2>&1 && ok "visible names list without password ($mode)" || ko "cannot list visible names ($mode)"
  fi
  if [ "$mode" != plain ]; then
    unchanged_wrong_password "$archive" && ok "wrong password leaves solid destinations untouched ($mode)" || ko "wrong password touched solid destinations ($mode)"
  fi
done
if 7z a -t7z out/mixed.7z src7/first.txt src7/empty >/dev/null 2>&1 &&
   7z a -t7z -p"$PW" -mhe=off out/mixed.7z src7/second.txt >/dev/null 2>&1; then
  7z l -slt out/mixed.7z > out/mixed-list.txt
  if grep -q 'Encrypted = +' out/mixed-list.txt && grep -q 'Encrypted = -' out/mixed-list.txt; then
    unchanged_wrong_password out/mixed.7z && ok "mixed plain/encrypted archive leaves destinations untouched" || ko "mixed archive touched destinations on wrong password"
  else
    ko "mixed fixture does not contain both encryption modes"
  fi
else
  ko "could not create mixed plain/encrypted fixture"
fi

echo
echo "H2) 7z methods and filters, both directions"
# Programs for every machine Arca filters, made up but with real headers, and
# PCM audio for Delta. ARM64 goes in a tree of its own: p7zip 16.02 has no
# ARM64 filter, which 7-Zip only gained in 23.01.
python3 - <<'PY'
import math, struct
from pathlib import Path
def code(n):
    out = bytearray()
    while len(out) < n:
        out += b'\xe8' + ((0x1000 + 16 * len(out)) & 0xffffffff).to_bytes(4, 'little') + b'\x48\x89\xc7\x90\x94\x00\x00\x00'
    return out[:n]
def head(fields, n=60000):
    out = code(n)
    out[:4096] = bytes(4096)
    for at, data in fields:
        out[at:at + len(data)] = data
    return bytes(out)
def pe(machine):
    return head([(0, b'MZ'), (0x3C, struct.pack('<I', 0x80)), (0x80, b'PE\0\0'),
                 (0x84, struct.pack('<H', machine)), (0x94, struct.pack('<H', 0xF0)),
                 (0x98, struct.pack('<H', 0x20B))])
def elf(machine, be):
    return head([(0, b'\x7fELF'), (4, bytes([2, 2 if be else 1, 1])),
                 (0x12, struct.pack('>H' if be else '<H', machine))])
def macho(cpu, be):
    magic = b'\xfe\xed\xfa\xcf' if be else b'\xcf\xfa\xed\xfe'
    return head([(0, magic), (4, struct.pack('>I' if be else '<I', cpu)),
                 (16, struct.pack('>I' if be else '<I', 4))])
def wav():
    frames = b''.join(struct.pack('<hh', int(math.sin(i / 9) * 12000), int(math.cos(i / 7) * 9000))
                      for i in range(30000))
    fmt = struct.pack('<4sIHHIIHH', b'fmt ', 16, 1, 2, 44100, 44100 * 4, 4, 16)
    return b'RIFF' + struct.pack('<I', 4 + len(fmt) + 8 + len(frames)) + b'WAVE' + fmt + \
        b'data' + struct.pack('<I', len(frames)) + frames
files = {
    'text/notes.txt': ''.join(f'line {i * 7919 % 977} of the notes\n' for i in range(40000)).encode(),
    'win/x64.dll': pe(0x8664), 'win/armnt.dll': pe(0x01C4), 'win/wince.dll': pe(0x01C2),
    'win/ia64.dll': pe(0x0200), 'linux/arm': elf(40, False), 'linux/ppc': elf(20, True),
    'linux/sparc': elf(43, True), 'mac/ppc': macho(18, True), 'audio/tone.wav': wav(),
}
for name, data in files.items():
    path = Path('src7m') / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
for name, data in {'win/arm64.dll': pe(0xAA64), 'linux/aarch64': elf(183, False),
                   'mac/arm64': macho(0x0100000C, False)}.items():
    path = Path('src7a') / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
PY
methods_of() {
  # Every coder token 7-Zip lists for the archive, one per line.
  "$1" l -slt "$2" </dev/null 2>/dev/null | sed -n 's/^Method = //p' | tr ' ' '\n' | sort -u
}
for codec in lzma2 lzma ppmd bzip2 deflate store; do
  archive="out/arca-m-$codec.7z"
  if ! "$ARCA" create "$archive" src7m -c "$codec" >/dev/null 2>&1; then
    ko "Arca creates 7z with -c $codec"; continue
  fi
  7z t "$archive" </dev/null >/dev/null 2>&1 && ok "7-Zip verifies Arca 7z (-c $codec)" || ko "7-Zip rejects Arca 7z (-c $codec)"
  rm -rf x7
  if 7z x -y -ox7 "$archive" </dev/null >/dev/null 2>&1 && compare_trees src7m x7/src7m; then
    ok "7-Zip extracts identical bytes (-c $codec)"
  else
    ko "7-Zip extraction differs (-c $codec)"
  fi
  case $codec in
    lzma2) want=LZMA2 ;; lzma) want=LZMA: ;; ppmd) want=PPMD ;;
    bzip2) want=BZip2 ;; deflate) want=Deflate ;; store) want=Copy ;;
  esac
  methods_of 7z "$archive" | grep -q "^$want" && ok "7-Zip lists $want for -c $codec" || ko "7-Zip does not list $want for -c $codec"
done
listed=$(methods_of 7z out/arca-m-lzma2.7z)
for filter in BCJ ARM ARMT PPC SPARC IA64 Delta:4; do
  printf '%s\n' "$listed" | grep -qx "$filter" && ok "Arca picked the $filter filter and 7-Zip undid it" || ko "no $filter filter in Arca's 7z"
done
# The ARM64 filter needs 7-Zip 23.01 or later: SEVENZIP when CI provides it.
SZ=${SEVENZIP:-7z}
if "$SZ" i 2>/dev/null | grep -qw ARM64; then
  if "$ARCA" create out/arca-arm64.7z src7a >/dev/null 2>&1; then
    rm -rf x7
    "$SZ" x -y -ox7 out/arca-arm64.7z </dev/null >/dev/null 2>&1 && compare_trees src7a x7/src7a &&
      ok "7-Zip extracts Arca's ARM64-filtered 7z" || ko "7-Zip cannot extract Arca's ARM64 7z"
    methods_of "$SZ" out/arca-arm64.7z | grep -qx ARM64 && ok "Arca picked the ARM64 filter" || ko "no ARM64 filter in Arca's 7z"
    rm -rf out/s-arm64.7z y7
    if "$SZ" a -t7z -mf=ARM64 out/s-arm64.7z src7a </dev/null >/dev/null 2>&1 &&
       "$ARCA" extract out/s-arm64.7z -o y7 >/dev/null 2>&1 && compare_trees src7a y7/src7a; then
      ok "Arca extracts 7-Zip's ARM64-filtered 7z"
    else
      ko "Arca cannot extract 7-Zip's ARM64 7z"
    fi
  else
    ko "Arca creates the ARM64 7z"
  fi
else
  echo "  skipped: $SZ has no ARM64 filter (7-Zip 23.01 or later, set SEVENZIP)"
fi
for method in -m0=LZMA -m0=PPMd -m0=BZip2 -m0=Deflate -m0=Copy -mf=BCJ -mf=ARM -mf=ARMT -mf=PPC -mf=SPARC -mf=IA64 -mf=Delta:4; do
  archive="out/seven-m${method#-m?=}.7z"
  archive=${archive/:/-}
  rm -f "$archive"
  if ! 7z a -t7z "$method" "$archive" src7m </dev/null >/dev/null 2>&1; then
    ko "7-Zip creates 7z with $method"; continue
  fi
  rm -rf y7
  if "$ARCA" test "$archive" >/dev/null 2>&1 && "$ARCA" extract "$archive" -o y7 >/dev/null 2>&1 &&
     compare_trees src7m y7/src7m; then
    ok "Arca reads 7-Zip's 7z with $method"
  else
    ko "Arca cannot read 7-Zip's 7z with $method"
  fi
done
# 7-Zip's multithreaded LZMA2 resets the dictionary every block, which Arca
# decodes on several threads; with 1 MiB dictionaries the 8 MB corpus has
# several. Arca's own -l fast 7z has 3 MiB runs.
rm -rf y7 out/seven-lzma2-mt.7z
if 7z a -t7z -m0=LZMA2:d=1m -mmt=4 out/seven-lzma2-mt.7z src </dev/null >/dev/null 2>&1 &&
   "$ARCA" extract out/seven-lzma2-mt.7z -o y7 >/dev/null 2>&1 && compare_trees src y7/src; then
  ok "Arca extracts 7-Zip's multithreaded LZMA2 7z"
else
  ko "Arca cannot extract 7-Zip's multithreaded LZMA2 7z"
fi
rm -rf y7
if "$ARCA" create out/arca-fast.7z src -l fast >/dev/null 2>&1 &&
   "$ARCA" extract out/arca-fast.7z -o y7 >/dev/null 2>&1 && compare_trees src y7/src; then
  ok "Arca extracts its own multithreaded LZMA2 7z"
else
  ko "Arca cannot extract its own multithreaded LZMA2 7z"
fi
echo
echo "I) XZ and TAR.XZ, both directions"
for niv in store fast normal best; do
  for j in 1 4; do
    $ARCA create out/a-$niv-$j.tar.xz src -l $niv -j $j >/dev/null 2>&1 || { ko "arca create .tar.xz (-l $niv -j $j)"; continue; }
    xz -tq out/a-$niv-$j.tar.xz 2>/dev/null && ok "xz -t accepts Arca's .tar.xz (-l $niv -j $j)" || ko "xz -t rejects Arca's .tar.xz (-l $niv -j $j)"
    rm -rf x; mkdir x; tar xJf out/a-$niv-$j.tar.xz -C x 2>/dev/null
    H=$(cd x/src 2>/dev/null && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
    [ "$H" = "$REF" ] && ok "tar -J returns identical bytes (-l $niv -j $j)" || ko "tar -J returns different data (-l $niv -j $j)"
  done
done
$ARCA create out/one.bin.xz src/binary.bin -j 4 >/dev/null 2>&1
[ "$(xz -dc out/one.bin.xz 2>/dev/null | sha256sum)" = "$(sha256sum < src/binary.bin)" ] && ok "xz -d reads Arca's standalone .xz" || ko "xz -d fails on Arca's standalone .xz"
$ARCA create out/two.xz src/text.txt src/binary.bin >/dev/null 2>&1 && ko "a standalone .xz accepted two inputs" || ok "a standalone .xz refuses two inputs"
[ -e out/two.xz ] && ko "the refused .xz was left on disk" || ok "the refused .xz left nothing behind"

tar cJf out/t.tar.xz src
cp out/t.tar.xz out/t.txz
for f in t.tar.xz t.txz; do
  rm -rf y; mkdir y
  $ARCA test out/$f >/dev/null 2>&1 || ko "Arca tests tar's $f"
  $ARCA extract out/$f -o y >/dev/null 2>&1 || { ko "arca extract $f"; continue; }
  H=$(cd y/src && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
  [ "$H" = "$REF" ] && ok "Arca extracts tar's $f without losing a byte" || ko "Arca mis-extracts $f"
done
# Several blocks in one stream: Arca decodes them on several threads.
xz -kc -T4 --block-size=1MiB src/binary.bin > out/blocks.xz
rm -rf y; mkdir y
$ARCA extract out/blocks.xz -o y >/dev/null 2>&1 && cmp -s y/blocks src/binary.bin && ok "Arca reads xz's multi-block .xz" || ko "Arca fails on xz's multi-block .xz"
rm -rf y; mkdir y
$ARCA extract out/a-fast-4.tar.xz -o y >/dev/null 2>&1 && compare_trees src y/src && ok "Arca reads its own multi-block .tar.xz" || ko "Arca fails on its own multi-block .tar.xz"
cp out/blocks.xz out/blocks-bad.xz
printf '\xDE\xAD\xBE\xEF' | dd of=out/blocks-bad.xz bs=1 seek=$(($(wc -c < out/blocks.xz) / 2)) conv=notrunc 2>/dev/null
rm -rf y; mkdir y
$ARCA test out/blocks-bad.xz >/dev/null 2>&1 && ko "a damaged block of a multi-block .xz passed the test" || ok "a damaged block of a multi-block .xz fails the test"
$ARCA extract out/blocks-bad.xz -o y >/dev/null 2>&1 && ko "a damaged multi-block .xz extracted" || ok "a damaged multi-block .xz fails to extract"
[ -z "$(ls -A y)" ] && ok "a damaged multi-block .xz publishes nothing" || ko "a damaged multi-block .xz left a partial file"
for check in none crc32 crc64 sha256; do
  xz -kc -T2 --check=$check src/text.txt > out/text-$check.txt.xz
  rm -rf y; mkdir y
  if $ARCA test out/text-$check.txt.xz >/dev/null 2>&1 && $ARCA extract out/text-$check.txt.xz -o y >/dev/null 2>&1 && cmp -s y/text-$check.txt src/text.txt; then
    ok "Arca reads xz's standalone .xz (--check=$check)"
  else
    ko "Arca fails on xz's standalone .xz (--check=$check)"
  fi
done
xz -kc src/text.txt > out/cat.xz; xz -kc src/binary.bin >> out/cat.xz
rm -rf y; mkdir y
$ARCA extract out/cat.xz -o y >/dev/null 2>&1 && [ "$(sha256sum < y/cat)" = "$(cat src/text.txt src/binary.bin | sha256sum)" ] && ok "Arca joins concatenated .xz streams like xz -d" || ko "Arca mishandles concatenated .xz streams"
cp out/t.tar.xz out/renamed.xz
$ARCA list out/renamed.xz 2>/dev/null | grep -q 'src/a/b/c/deep.dat' && ok "a TAR inside a .xz is listed as TAR.XZ" || ko "a TAR inside a .xz was not recognised"

cp out/one.bin.xz out/bad.xz
printf '\xDE\xAD\xBE\xEF' | dd of=out/bad.xz bs=1 seek=4000 conv=notrunc 2>/dev/null
rm -rf y; mkdir y
$ARCA test out/bad.xz >/dev/null 2>&1 && ko "corrupt .xz not detected" || ok "corrupt .xz detected, exits with an error"
$ARCA extract out/bad.xz -o y >/dev/null 2>&1 && ko "corrupt .xz extracted" || ok "corrupt .xz extraction fails"
[ -z "$(ls -A y)" ] && ok "a corrupt .xz publishes nothing" || ko "a corrupt .xz left a partial file"
head -c 100000 out/a-normal-1.tar.xz > out/cut.tar.xz
rm -rf y; mkdir y
$ARCA extract out/cut.tar.xz -o y >/dev/null 2>&1 && ko "truncated .tar.xz extracted" || ok "truncated .tar.xz fails"
echo
echo "J) bzip2 and Zstandard, both directions"
for codec in bz2 zst; do
  for j in 1 4; do
    $ARCA create out/a-$j.tar.$codec src -l fast -j $j >/dev/null 2>&1 || { ko "arca create .tar.$codec (-j $j)"; continue; }
    if [ $codec = bz2 ]; then bzip2 -tq out/a-$j.tar.$codec 2>/dev/null; else zstd -tq out/a-$j.tar.$codec 2>/dev/null; fi &&
      ok "the $codec tool accepts Arca's .tar.$codec (-j $j)" || ko "the $codec tool rejects Arca's .tar.$codec (-j $j)"
    rm -rf x; mkdir x
    if [ $codec = bz2 ]; then tar xjf out/a-$j.tar.$codec -C x 2>/dev/null; else zstd -dc out/a-$j.tar.$codec 2>/dev/null | tar xf - -C x 2>/dev/null; fi
    H=$(cd x/src 2>/dev/null && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
    [ "$H" = "$REF" ] && ok "tar returns identical bytes from Arca's .tar.$codec (-j $j)" || ko "tar returns different data from Arca's .tar.$codec (-j $j)"
  done
  $ARCA create out/one.bin.$codec src/binary.bin >/dev/null 2>&1
  if [ $codec = bz2 ]; then D="bzip2 -dc"; else D="zstd -dcq"; fi
  [ "$($D out/one.bin.$codec 2>/dev/null | sha256sum)" = "$(sha256sum < src/binary.bin)" ] && ok "$D reads Arca's standalone .$codec" || ko "$D fails on Arca's standalone .$codec"
  $ARCA create out/two.$codec src/text.txt src/binary.bin >/dev/null 2>&1 && ko "a standalone .$codec accepted two inputs" || ok "a standalone .$codec refuses two inputs"
done

tar cjf out/t.tar.bz2 src
cp out/t.tar.bz2 out/t.tbz2
zstd -qc out/a.tar > out/t.tar.zst
cp out/t.tar.zst out/t.tzst
for f in t.tar.bz2 t.tbz2 t.tar.zst t.tzst; do
  rm -rf y; mkdir y
  $ARCA test out/$f >/dev/null 2>&1 || ko "Arca tests the tools' $f"
  $ARCA extract out/$f -o y >/dev/null 2>&1 || { ko "arca extract $f"; continue; }
  H=$(cd y/src && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
  [ "$H" = "$REF" ] && ok "Arca extracts the tools' $f without losing a byte" || ko "Arca mis-extracts $f"
done
bzip2 -kc src/text.txt > out/cat.bz2; bzip2 -kc src/binary.bin >> out/cat.bz2
zstd -qc src/text.txt > out/cat.zst; zstd -qc --no-check src/binary.bin >> out/cat.zst
for f in cat.bz2 cat.zst; do
  rm -rf y; mkdir y
  $ARCA extract out/$f -o y >/dev/null 2>&1 && [ "$(sha256sum < y/cat)" = "$(cat src/text.txt src/binary.bin | sha256sum)" ] && ok "Arca joins concatenated streams in $f" || ko "Arca mishandles concatenated streams in $f"
done
cp out/t.tar.zst out/renamed.bz2
$ARCA list out/renamed.bz2 2>/dev/null | grep -q 'src/a/b/c/deep.dat' && ok "a Zstandard TAR named .bz2 is still listed as a TAR" || ko "a Zstandard TAR named .bz2 was not recognised"

for codec in bz2 zst; do
  cp out/one.bin.$codec out/bad.$codec
  printf '\xDE\xAD\xBE\xEF' | dd of=out/bad.$codec bs=1 seek=4000 conv=notrunc 2>/dev/null
  rm -rf y; mkdir y
  $ARCA test out/bad.$codec >/dev/null 2>&1 && ko "corrupt .$codec not detected" || ok "corrupt .$codec detected, exits with an error"
  $ARCA extract out/bad.$codec -o y >/dev/null 2>&1 && ko "corrupt .$codec extracted" || ok "corrupt .$codec extraction fails"
  [ -z "$(ls -A y)" ] && ok "a corrupt .$codec publishes nothing" || ko "a corrupt .$codec left a partial file"
  head -c 100000 out/a-1.tar.$codec > out/cut.tar.$codec
  rm -rf y; mkdir y
  $ARCA extract out/cut.tar.$codec -o y >/dev/null 2>&1 && ko "truncated .tar.$codec extracted" || ok "truncated .tar.$codec fails"
done

zip -qr -Z bzip2 out/bzip2.zip src
rm -rf y; mkdir y
$ARCA test out/bzip2.zip >/dev/null 2>&1 && ok "Arca tests a ZIP with bzip2 entries" || ko "Arca fails to test a ZIP with bzip2 entries"
$ARCA extract out/bzip2.zip -o y >/dev/null 2>&1
H=$(cd y/src 2>/dev/null && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
[ "$H" = "$REF" ] && ok "Arca extracts bzip2 ZIP entries without losing a byte" || ko "Arca mis-extracts bzip2 ZIP entries"

echo
echo "J2) Standalone gzip, both directions"
$ARCA create out/one.bin.gz src/binary.bin -l best >/dev/null 2>&1 || ko "arca create .gz"
gzip -tq out/one.bin.gz 2>/dev/null && ok "gzip -t accepts Arca's standalone .gz" || ko "gzip -t rejects Arca's standalone .gz"
[ "$(gzip -dc out/one.bin.gz 2>/dev/null | sha256sum)" = "$(sha256sum < src/binary.bin)" ] && ok "gzip -d reads Arca's standalone .gz" || ko "gzip -d fails on Arca's standalone .gz"
$ARCA create out/two.gz src/text.txt src/binary.bin >/dev/null 2>&1 && ko "a standalone .gz accepted two inputs" || ok "a standalone .gz refuses two inputs"
[ -e out/two.gz ] && ko "the refused .gz was left on disk" || ok "the refused .gz left nothing behind"
gzip -c src/text.txt > out/text.txt.gz
rm -rf y; mkdir y
if $ARCA test out/text.txt.gz >/dev/null 2>&1 && $ARCA extract out/text.txt.gz -o y >/dev/null 2>&1 && cmp -s y/text.txt src/text.txt; then
  ok "Arca reads gzip's standalone .gz"
else
  ko "Arca fails on gzip's standalone .gz"
fi
# Several members, as cat a.gz b.gz and gzip -c ... >> write them.
gzip -c src/text.txt > out/cat.gz; gzip -c src/binary.bin >> out/cat.gz
rm -rf y; mkdir y
$ARCA extract out/cat.gz -o y >/dev/null 2>&1 && [ "$(sha256sum < y/cat)" = "$(cat src/text.txt src/binary.bin | sha256sum)" ] && ok "Arca joins the members of a multi-member .gz" || ko "Arca mishandles a multi-member .gz"
gzip -c out/a.tar > out/bundle.gz
$ARCA list out/bundle.gz 2>/dev/null | grep -q 'src/a/b/c/deep.dat' && ok "a TAR behind a bare .gz is listed as a TAR" || ko "a TAR behind a bare .gz was not recognised"
cp out/one.bin.gz out/bad.gz
printf '\xDE\xAD\xBE\xEF' | dd of=out/bad.gz bs=1 seek=4000 conv=notrunc 2>/dev/null
rm -rf y; mkdir y
$ARCA test out/bad.gz >/dev/null 2>&1 && ko "corrupt .gz not detected" || ok "corrupt .gz detected, exits with an error"
$ARCA extract out/bad.gz -o y >/dev/null 2>&1 && ko "corrupt .gz extracted" || ok "corrupt .gz extraction fails"
[ -z "$(ls -A y)" ] && ok "a corrupt .gz publishes nothing" || ko "a corrupt .gz left a partial file"
head -c 100000 out/one.bin.gz > out/cut.gz
rm -rf y; mkdir y
$ARCA extract out/cut.gz -o y >/dev/null 2>&1 && ko "truncated .gz extracted" || ok "truncated .gz fails"
[ -z "$(ls -A y)" ] && ok "a truncated .gz publishes nothing" || ko "a truncated .gz left a partial file"

echo
if [ "${ARCA_TEST_RAR:-1}" = 1 ]; then
  echo "RAR) External fixtures -> Arca (read-only)"
  FIXTURES="$ROOT/crates/arca-rar/tests/fixtures"
  for f in plain stored solid encrypted headers; do
    ARGS=()
    case "$f" in encrypted|headers) ARGS=(-p arca-test-only);; esac
    rm -rf rar-out
    "$ARCA" test "$FIXTURES/$f.rar" "${ARGS[@]}" >/dev/null 2>&1 &&
      "$ARCA" extract "$FIXTURES/$f.rar" -o rar-out "${ARGS[@]}" >/dev/null 2>&1 &&
      python3 -c 'from pathlib import Path; p=Path("rar-out"); assert (p/"first.txt").read_bytes()==b"Arca RAR fixture alpha\n"*64; assert (p/"folder/second.txt").read_bytes()==b"Arca RAR fixture beta\n"*64' &&
      ok "Arca reads official RAR fixture $f" || ko "RAR fixture $f"
    if [ -n "${UNRAR:-}" ]; then
      rm -rf unrar-out; mkdir unrar-out
      "$UNRAR" x -idq -o+ -parca-test-only "$FIXTURES/$f.rar" unrar-out/ &&
        diff -r rar-out unrar-out &&
        ok "Arca and UnRAR produce identical $f files" || ko "UnRAR comparison $f"
    fi
  done
  rm -rf rar-bad-password
  "$ARCA" extract "$FIXTURES/encrypted.rar" -o rar-bad-password -p wrong >/dev/null 2>&1 &&
    ko "RAR wrong password accepted" || ok "RAR wrong password rejected"
  [ ! -e rar-bad-password ] && ok "RAR failure publishes nothing" || ko "RAR failure touched destination"
  for part in 1 4; do
    rm -rf rar-out
    "$ARCA" test "$FIXTURES/volume.part$part.rar" >/dev/null 2>&1 &&
      "$ARCA" extract "$FIXTURES/volume.part$part.rar" -o rar-out >/dev/null 2>&1 &&
      python3 -c 'from pathlib import Path; p=Path("rar-out"); assert (p/"first.txt").read_bytes()==b"Arca RAR fixture alpha\n"*64; assert (p/"folder/second.txt").read_bytes()==b"Arca RAR fixture beta\n"*64' &&
      ok "RAR complete set resolved from volume $part" || ko "RAR volume $part resolution"
  done
  ARCA="$ARCA" python3 "$ROOT/crates/arca-rar/tests/compare-matrix.py" &&
    ok "RAR independent generation/volume/dictionary matrix" || ko "RAR independent matrix"
  echo
  echo "RAR) Arca creates solid, encrypted, hidden, volume and recovery RAR5 -> Arca and UnRAR"
  # Each case is a name and the create options for it; -p means the archive
  # is read back with the password too.
  for case in "solid:--solid" "encrypted:-p arca-pw" "hidden:-p arca-pw --hide-names" \
      "recovery:--recovery 3" "volumes:-v 2m" \
      "everything:--solid -p arca-pw --hide-names -v 2m --recovery 5"; do
    name=${case%%:*}; opts=${case#*:}
    PW=(); case "$opts" in *-p*) PW=(-p arca-pw);; esac
    rm -rf rar-new; mkdir rar-new
    # shellcheck disable=SC2086
    "$ARCA" create "rar-new/$name.rar" src -l fast $opts >/dev/null 2>&1 || { ko "arca create $name .rar"; continue; }
    first="rar-new/$name.rar"; [ -e "$first" ] || first="rar-new/$name.part1.rar"
    case "$opts" in
      *-v*)
        big=0; for p in rar-new/"$name".part*.rar; do [ "$(stat -c %s "$p")" -le 2097152 ] || big=1; done
        [ "$(ls rar-new | wc -l)" -gt 1 ] && [ $big = 0 ] &&
          ok "the $name set has several volumes, none over 2 MiB" || ko "the $name set has the wrong volumes";;
    esac
    rm -rf rar-out
    "$ARCA" extract "$first" -o rar-out "${PW[@]}" >/dev/null 2>&1
    H=$(cd rar-out/src 2>/dev/null && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
    [ "$H" = "$REF" ] && ok "Arca reads back its $name .rar" || ko "Arca mis-reads its $name .rar"
    if [ -n "${UNRAR:-}" ]; then
      "$UNRAR" t -idq -parca-pw "$first" >/dev/null 2>&1 && ok "UnRAR tests Arca's $name .rar" || ko "UnRAR rejects Arca's $name .rar"
      rm -rf unrar-out; mkdir unrar-out
      "$UNRAR" x -idq -o+ -parca-pw "$first" unrar-out/ >/dev/null 2>&1
      H=$(cd unrar-out/src 2>/dev/null && find . -type f | sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
      [ "$H" = "$REF" ] && ok "UnRAR extracts Arca's $name .rar identically" || ko "UnRAR mis-extracts Arca's $name .rar"
      case "$opts" in
        *-p*) "$UNRAR" t -idq -pwrong "$first" >/dev/null 2>&1 &&
                ko "UnRAR accepts a wrong password for $name" || ok "UnRAR refuses a wrong password for $name";;
      esac
    fi
  done
  rm -rf rar-new rar-out unrar-out
  echo
fi
echo "ISO) genisoimage / xorriso images -> Arca, compared with bsdtar and 7z (read-only)"
if command -v genisoimage >/dev/null && command -v xorriso >/dev/null && command -v bsdtar >/dev/null; then
  rm -rf iso; mkdir -p iso/src/deep/1/2/3/4/5/6/7/8/9
  cp -r src/a src/text.txt src/binary.bin iso/src/
  printf 'ñandú\n' > "iso/src/año con espacios.txt"
  printf 'bottom\n' > iso/src/deep/1/2/3/4/5/6/7/8/9/leaf.txt
  ISO_REF=$(cd iso/src && find . -type f | sort | xargs -d '\n' sha256sum | sha256sum | cut -d' ' -f1)
  genisoimage -quiet -o iso/plain.iso iso/src 2>/dev/null
  genisoimage -quiet -J -joliet-long -o iso/joliet.iso iso/src 2>/dev/null
  genisoimage -quiet -R -o iso/rr-moved.iso iso/src 2>/dev/null
  xorriso -as mkisofs -quiet -R -J -o iso/xorriso.iso iso/src 2>/dev/null
  for f in plain joliet rr-moved xorriso; do
    rm -rf iso/arca iso/bsdtar iso/7z; mkdir iso/bsdtar
    "$ARCA" test iso/$f.iso >/dev/null 2>&1 && ok "arca test accepts $f.iso" || ko "arca test rejects $f.iso"
    "$ARCA" extract iso/$f.iso -o iso/arca >/dev/null 2>&1 || ko "arca extract $f.iso"
    bsdtar -xf iso/$f.iso -C iso/bsdtar 2>/dev/null
    rm -rf iso/bsdtar/rr_moved
    diff -r iso/arca iso/bsdtar >/dev/null && ok "Arca and bsdtar extract identical $f.iso trees" || ko "Arca and bsdtar differ on $f.iso"
    # p7zip 16.02 ignores Rock Ridge relocation (CL/RE) and decodes NM names
    # as Latin-1, so it is only a reference for the other images.
    if command -v 7z >/dev/null && [ $f != rr-moved ]; then
      7z x -o"iso/7z" iso/$f.iso >/dev/null 2>&1
      rm -rf iso/7z/rr_moved iso/7z/'[BOOT]'
      diff -r iso/arca iso/7z >/dev/null && ok "Arca and 7z extract identical $f.iso trees" || ko "Arca and 7z differ on $f.iso"
    fi
    # Without Rock Ridge, genisoimage drops directories deeper than 8 levels.
    case $f in
      plain|joliet) ;;
      *) H=$(cd iso/arca && find . -type f | sort | xargs -d '\n' sha256sum | sha256sum | cut -d' ' -f1)
         [ "$H" = "$ISO_REF" ] && ok "$f.iso returns the source bytes and names" || ko "$f.iso differs from the source";;
    esac
  done
  ln -s text.txt iso/src/link
  xorriso -as mkisofs -quiet -R -o iso/link.iso iso/src 2>/dev/null
  "$ARCA" list iso/link.iso 2>&1 >/dev/null | grep -q "skipped 1 symbolic" && ok "Rock Ridge symlink skipped with a note" || ko "Rock Ridge symlink note missing"
  "$ARCA" create iso/new.iso src >/dev/null 2>&1 && ko "created an ISO" || ok "ISO creation refused"
  [ ! -e iso/new.iso ] && ok "refused ISO creation wrote nothing" || ko "refused ISO creation left a file"
  head -c 100000 iso/joliet.iso > iso/cut.iso
  "$ARCA" test iso/cut.iso >/dev/null 2>&1 && ko "truncated ISO accepted" || ok "truncated ISO rejected"
  if [ "${ARCA_TEST_ISO_BIG:-0}" = 1 ]; then
    rm -rf iso/big; mkdir -p iso/big/src
    truncate -s 4700000000 iso/big/src/huge.bin
    printf 'end-marker' | dd of=iso/big/src/huge.bin bs=1 seek=4699999990 conv=notrunc 2>/dev/null
    xorriso -as mkisofs -quiet -R -iso-level 3 -o iso/big/big.iso iso/big/src 2>/dev/null
    "$ARCA" extract iso/big/big.iso -o iso/big/out >/dev/null 2>&1 &&
      cmp -s iso/big/out/huge.bin iso/big/src/huge.bin &&
      ok "4.7 GB multi-extent file extracts byte for byte" || ko "multi-extent file"
    rm -rf iso/big
  fi
else
  echo "  skipped: needs genisoimage, xorriso and bsdtar"
fi
echo
echo "-------------------------------------------"
echo "  $OK passed, $KO failed"
[ $KO -eq 0 ] || exit 1
