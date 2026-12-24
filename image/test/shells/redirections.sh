#!/bin/bash
# Writes scripts in the form of scripts.txt: each kind of command with each kind of
# redirection. One half of the commands ends with a condition that is false, and
# goes on with `set -e`. The other half fails, and ends the script.
#
#   redirections.sh <name of the shell>
# shellcheck disable=SC2016 # The scripts expand the variables.
set -euo pipefail

declare -A goes_on=(
    [while]='while read -r l; do [ "$l" = x ] && echo "$l"; done'
    [until]='i=0; until [ $i = 2 ]; do i=$((i+1)); [ $i = 1 ] && echo $i; done'
    [for]='for i in 1 2; do [ $i = 1 ] && echo $i; done'
    [for-numbers]='for ((i=1; i<3; i++)); do [ $i = 1 ] && echo $i; done'
    [if]='if true; then [ -d /none ] && echo no; fi'
    [else]='if false; then :; else [ -d /none ] && echo no; fi'
    [case]='case a in a) [ -d /none ] && echo no;; esac'
    [group]='{ echo in; [ -d /none ] && echo no; }'
    [subshell]='(echo in; [ -d /none ] || [ -d /nope ] || echo yes)'
    [nested]='{ for i in 1 2; do if [ $i = 2 ]; then [ -d /none ] && echo no; fi; done; }'
    [negated]='{ ! true; }'
    [test]='[[ a = a ]]'
    [number]='((1))'
    [simple]='echo in'
)
declare -A fails=(
    [while]='while read -r l; do [ "$l" != b ] || (exit 4); done'
    [until]='i=0; until [ $i = 2 ]; do i=$((i+1)); (exit $i); done'
    [for]='for i in 1 2; do (exit $((i-1))); done'
    [for-numbers]='for ((i=1; i<3; i++)); do (exit $((i-1))); done'
    [if]='if true; then echo in; false; fi'
    [else]='if false; then :; else (exit 4); fi'
    [case]='case a in a) (exit 4);; esac'
    [group]='{ echo in; (exit 4); }'
    [subshell]='(echo in; [ -d /none ] && echo no)'
    [nested]='{ for i in 1 2; do if [ $i = 2 ]; then (exit 4); fi; done; }'
    [negated]='{ ! true; false; }'
    [test]='[[ a = b ]]'
    [number]='((0))'
    [simple]='false'
)
redirections=(
    '<in' '>out' '>>out' '2>/dev/null' '2>&1' '<in >out 2>&1' '3<in' '< <(cat in)'
    '<<<x' $'<<X\na\nx\nb\nX' '</none/in' '>/none/out'
)
# In dash, this is a command in the background.
[ "$1" = dash ] || redirections+=('&>out')

write() { # name, command
    local number=0 redirection
    for redirection in "${redirections[@]}"; do
        number=$((number + 1))
        # A here document needs the end of its line.
        cat <<END
### $1-$number
printf 'a\nx\nb\n' >in
f() {
    $2 $redirection
    echo "after in f"
}
f <in; echo "without: \$?"
(set -e; f <in); echo "function: \$?"
(
    set -e
    $2 $redirection
    echo after
) <in; echo "subshell: \$?"
x=\$(
    exec <in
    set -e
    $2 $redirection
    echo after
); echo "substitution: \$? \$x"
f <in || echo "condition: \$?"
set -e
exec <in
$2 $redirection
echo after
END
    done
}

for kind in "${!goes_on[@]}"; do
    write "goes-on-$kind" "${goes_on[$kind]}"
    write "fails-$kind" "${fails[$kind]}"
done
