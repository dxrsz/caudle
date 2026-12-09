#!/bin/sh
# usage: grade.sh TASK COMMAND...  -> runs COMMAND on each hidden test input
# and compares its output. Prints "TASK: passed/total".
D=$(cd "$(dirname "$0")/.." && pwd)
task=$1; shift
pass=0; total=0
for in in "$D/tasks/$task/tests"/*.in; do
  total=$((total + 1))
  if "$@" < "$in" 2>/dev/null | cmp -s - "${in%.in}.out"; then pass=$((pass + 1)); fi
done
echo "$task: $pass/$total"
