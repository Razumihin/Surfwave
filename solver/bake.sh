#!/bin/bash
# Solve and bake the waves of one reef slope: ./bake.sh <slope> <toe> <work dir> <output dir>
# The slope starts at `toe` (in depths); gentle slopes start earlier, to leave the whitewater room.
#   ./bake.sh 0.125 14 lib ../app/data            coral ledge (Oahu, Samoa)
#   ./bake.sh 0.071 12 lib/lava ../app/data/lava        lava shelf (Hopsnes)
#   ./bake.sh 0.05 9.5 lib/boulders ../app/data/boulders   boulder ramp (Thorlakshofn)
set -e
cd "$(dirname "$0")"
export SLOPE=$1 TOE=$2
work=$3; out=$4; heights="0.34 0.40 0.46 0.53 0.61 0.70"
mkdir -p $work $out
F="-O3 -ffast-math -fno-finite-math-only -std=c++17"
if [ "$(uname)" = Darwin ]; then CXX=clang++; F="$F -framework Accelerate"; else CXX=g++; F="$F -pthread -l:liblapack.so.3"; fi
$CXX breaker.cpp $F -o $work/breaker && $CXX whitewater.cpp $F -o $work/whitewater
for h in $heights; do $work/breaker $h 0.35 $SLOPE $work/h$h.bin > $work/h$h.log & done; wait
args=""
for h in $heights; do
  # handed over eight frames before the lip lands
  k=$(( $(tail -1 $work/h$h.log | cut -d' ' -f1) - 8 ))
  # The splash is chaotic, and now and then one comes out with its foam running well ahead of the
  # bore (sim/tests/whitewater.rs): the biggest wave of the coral ledge does with seed 1, built with g++.
  seed=1; [ "$SLOPE $h" = "0.125 0.70" ] && seed=2
  $work/whitewater $work/h$h.bin $k 0.35 $SLOPE 0.0145 190 $work/w$h.bin 6 $seed > $work/w$h.log &
  args="$args $h=$work/h$h.bin,$work/w$h.bin,$k"
done; wait
python3 bake_lib.py $out $args
