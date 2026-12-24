# The usual tools, with the options that scripts for documents need.
set -euo pipefail
cd "$(mktemp -d)"

printf 'PAPERLESS_X=1\n#comment\nname: Foo  \nname: Bar\n\n' >file
sed -i 's/Foo/Baz/; /^#/d' file
cat file
sed -n '/name/{s/name: *//;p}' file
sed -E 's/([a-z]+): (\w+)/\2=\1/' file
sed '1i first' file | head -n 2
sed 's|/|_|g' <<<a/b

grep -c name file
grep -oE '[0-9]+' file
grep -n Bar file
grep -qi BAZ file && echo found
grep -rl Bar .
echo 'id: 42;' | grep -oP 'id: \K\d+'
echo x | grep y || echo "nothing: $?"

printf 'c 3\na 1\nb 2\n' >numbers
sort numbers
sort -k 2 -n -r numbers
awk '{ sum += $2; print $1 } END { print sum, NR }' numbers
awk -F= -v wanted=1 '$2 == wanted { printf "%s-%03d\n", $1, $2 }' file
awk 'BEGIN { print toupper("x") substr("hello", 2, 3) length("abc"); gsub("a", "b"); print split("a:b", p, ":") }'
cut -d ' ' -f 2 numbers | paste -s -d ,
tr '[:lower:]' '[:upper:]' <numbers
printf 'a\na\nb\n' | uniq -c | awk '{ print $1, $2 }'
head -c 3 numbers
tail -n +2 numbers
tac numbers
seq -w 8 10
sha256sum numbers
md5sum <numbers
base64 <numbers | base64 --decode | wc -l

umask 022
mkdir -p in/sub out
echo 1 >in/a.pdf
echo 22 >"in/b c.PDF"
echo 3 >in/sub/d.txt
touch -d '2020-01-02 03:04:05 UTC' in/a.pdf
find in -type f | sort
find in -iname '*.pdf' -print0 | sort -z | xargs -0 -n 1 basename
find in -name '*.txt' -exec cp {} out/ \;
find in -type f -mtime +30
find in -maxdepth 1 -type f -size -2 | wc -l
find in -name '*.pdf' -printf '%f %s %m\n'
find out -type f -delete
ls -A out

stat -c '%s %a %U %Y' in/a.pdf
date -u -r in/a.pdf +%Y-%m-%d
date -u -d '2026-12-24 10:00 UTC' '+%F %T'
date -u -d @86400 +%s
chmod -R u+rwX,go-w in
chown -R 1000:1000 in
stat -c %u:%g in/a.pdf
tar -czf all.tar.gz in
tar -tzf all.tar.gz | sort
mkdir copy
tar -xzf all.tar.gz -C copy
cmp in/a.pdf copy/in/a.pdf && echo same
diff -u in/a.pdf "in/b c.PDF" | tail -n +3 || true
gzip -k in/a.pdf
zcat in/a.pdf.gz
gzip -d <in/a.pdf.gz
ln -s in link
readlink -f link | sed 's|.*/||'
mv in/a.pdf moved.pdf
cp -a in second
install -d -m 750 private
stat -c %a private
dd if=/dev/zero of=zeros bs=1k count=4 2>/dev/null
wc -c <zeros
du -k zeros | awk '{ print $2 }'
df . | wc -l
id -u
timeout 5 echo "in time"
timeout 0.1 sleep 5 || echo "too late: $?"
curl --silent --max-time 2 http://127.0.0.1:1/ || echo "curl: $?"
file --brief --mime-type /etc/passwd
