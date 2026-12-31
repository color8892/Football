#!/bin/sh
# Winger and runner learn what follows the first contact, too (A199). Each
# learns with the other one of A197 fixed, against the opponents of A198.
#   train_second.sh FOLDER WINGER RECEIVER
set -eu
out=$1 winger=$2 receiver=$3
run() { python3 -B "$@"; }
round() { # learner, seed, options of the fixed side
	learner=$1 seed=$2
	shift 2
	[ -f "$out/$learner-kept.pt" ] && return
	[ -f "$out/$learner/train/report.json" ] || run training/collect_pair.py "$learner" "$out/$learner/train" --pool --seconds 12 --seed "$seed" "$@"
	[ -f "$out/$learner/val/report.json" ] || run training/collect_pair.py "$learner" "$out/$learner/val" --pool --seconds 12 --seed $((seed + 100000)) --count 700 --matches 250 "$@"
	OMP_NUM_THREADS=16 run training/fit_winger.py "$out/$learner" --learner "$learner" --second
	cp "$out/$learner/$learner.pt" "$out/$learner.pt"
	run training/reward_second.py "$out/$learner.pt"
}
mkdir -p "$out"
round winger 11800000 --receiver "$receiver"
round receiver 12000000 --winger "$winger"
