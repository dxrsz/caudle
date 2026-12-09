#!/bin/sh
# usage: grade.sh GENERATED COMMAND...  -> runs COMMAND on each hidden input.
gen=$1; shift
pass=0; total=0
for in in "$gen"/tests/*.in; do
  total=$((total + 1))
  if "$@" < "$in" 2>/dev/null | cmp -s - "${in%.in}.out"; then pass=$((pass + 1)); fi
done
echo "$pass/$total"
