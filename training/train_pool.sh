#!/bin/sh
# Winger, then runner, against many ways to defend a cross (A198). Starts from
# the pair of A197. Finished rounds are kept when it starts again.
#   train_pool.sh FOLDER RECEIVER
set -eu
out=$1 receiver=$2
run() { python3 -B "$@"; }
round() { # name, learner, seed, options of the fixed side
	name=$1 learner=$2 seed=$3
	shift 3
	[ -f "$out/$name/$learner.pt" ] && return
	[ -f "$out/$name/train/report.json" ] || run training/collect_pair.py "$learner" "$out/$name/train" --pool --seed "$seed" "$@"
	[ -f "$out/$name/val/report.json" ] || run training/collect_pair.py "$learner" "$out/$name/val" --pool --seed $((seed + 100000)) --count 700 --matches 250 "$@"
	OMP_NUM_THREADS=16 run training/fit_winger.py "$out/$name" --learner "$learner"
}
mkdir -p "$out"
round 1-winger winger 11200000 --receiver "$receiver"
round 2-receiver receiver 11400000 --winger "$out/1-winger/winger.pt"
