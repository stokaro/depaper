# The language of the shell, as start scripts and import scripts use it.
set -euo pipefail

name="Ada"
readonly limit=3
greet() {
    local who=${1:-nobody}
    echo "hello $who"
}
greet
greet "$name Lovelace"

count=0
while ((count < limit)); do
    count=$((count + 1))
    [[ $count == 2 ]] && continue
    echo "round $count"
done
for ((count = 0; count < 3; count++)); do echo -n "$count "; done
echo
for word in one two "three four"; do printf '%-12s|\n' "$word"; done
case "report.PDF" in
*.pdf | *.PDF) echo "a PDF" ;;
*) echo "another file" ;;
esac
echo "$((2 ** 10)) $((17 % 5)) $((5 > 3 ? 1 : 0)) $((0x1f))"

path=/data/in/My.Report.final.pdf
base=${path##*/}
echo "$base ${path%/*} ${path%.*} ${path##*.} ${base%%.*} ${#path}"
echo "${base/Report/X} ${base//./_} ${base,,} ${base^^} ${base:3:6} ${base: -3}"
echo "${NOT_SET:-default} ${base:+set} {1..5} "{1..5} "$(echo "nested $(echo deep)")"
echo $'tab\there' "$(printf '%05d %x %s' 314 255 end)"

tags=(tax 2026 "two words")
tags+=(last)
echo "${#tags[@]} ${tags[2]} ${tags[*]:1:2} ${!tags[*]}"
unset 'tags[0]'
for tag in "${tags[@]}"; do echo "<$tag>"; done
declare -A folders=(["invoice"]=Invoices ["letter"]=Letters)
folders["other"]=Other
for kind in invoice letter other; do echo "$kind ${folders[$kind]}"; done
echo "${#folders[@]} ${folders["none"]:-nothing}"
IFS=, read -r -a parts <<<"a,b c,d"
echo "${#parts[@]} ${parts[1]}"
mapfile -t rows < <(printf 'x 1\ny 2\n')
echo "${rows[1]}"

text="Invoice 2026-12-24 no. 42"
if [[ $text =~ ([0-9]{4})-([0-9]{2}) ]]; then
    echo "${BASH_REMATCH[1]} and ${BASH_REMATCH[2]}"
fi
[[ $text == Invoice* && ! $text == *offer* ]] && echo "an invoice"
[ -n "$text" ] && [ 3 -lt 10 ] && echo "both"
[[ -d /etc && -r /etc/passwd && ! -e /nothing ]] && echo "files"

cat <<END
the name is $name, and 1 + 1 is $((1 + 1))
END
cat <<'END'
the name is $name
END

work=$(mktemp -d)
trap 'rm -r "$work"; echo "the end"' EXIT
{
    echo "first"
    echo "a mistake" >&2
} >"$work/output" 2>"$work/errors"
echo "second" >>"$work/output"
while IFS= read -r line; do echo "line: $line"; done <"$work/output"
cat "$work/errors"
(cd "$work" && ls)

while getopts "ab:" option -a -b value; do echo "$option ${OPTARG:-}"; done
code=0
(exit 7) || code=$?
echo "code $code"
code=0
false | true || code=$?
echo "a part of a pipe fails: $code"
bash -c 'set -e; false; echo never' || echo "set -e ends the script"
bash -c 'echo "$1 $#"' name "an argument" 2
sleep 0.1 &
wait $!
echo "waited: $?"
