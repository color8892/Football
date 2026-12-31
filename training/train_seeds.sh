#!/bin/sh
# Independent repetitions of A200 for the league (A201): new matches, new networks.
# The practice data of A199 and the pair that plays the matches (A197) are the same for all.
#   train_seeds.sh FOLDER OLD_RUN WINGER RECEIVER STEPS JOBS
set -eu
out=$1 old=$2 winger=$3 receiver=$4 steps=$5 jobs=$6
for k in 2 3; do
	run=$out/seed-$k first=$((12500000 + 200000 * k))
	[ -f "$run/fit.json" ] && continue
	python3 -B training/collect_closed.py "$run/train" --winger "$winger" --receiver "$receiver" --steps "$steps" --seed $first --workers "$jobs"
	python3 -B training/collect_closed.py "$run/val" --winger "$winger" --receiver "$receiver" --steps 1000000 --seed $((first + 100000)) --workers "$jobs"
	python3 -B training/fit_closed.py "$run" --old "$old" --base-winger "$winger" --base-receiver "$receiver" --seeds $((k * 100 + 1)) $((k * 100 + 2)) $((k * 100 + 3))
done
