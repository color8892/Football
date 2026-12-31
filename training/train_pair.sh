#!/bin/sh
# Winger and runner in turn, the other one fixed each time (A197). One round
# after another on this CPU. Finished rounds are kept when it starts again.
#   train_pair.sh FOLDER
set -eu
out=$1
run() { python3 -B "$@"; }
round() { # name, learner, seed, options of the fixed side
	name=$1 learner=$2 seed=$3
	shift 3
	[ -f "$out/$name/$learner.pt" ] && return
	[ -f "$out/$name/train/report.json" ] || run training/collect_pair.py "$learner" "$out/$name/train" --seed "$seed" "$@"
	[ -f "$out/$name/val/report.json" ] || run training/collect_pair.py "$learner" "$out/$name/val" --seed $((seed + 100000)) --count 700 --matches 250 "$@"
	OMP_NUM_THREADS=16 run training/fit_winger.py "$out/$name" --learner "$learner"
}
mkdir -p "$out"
round 1-winger winger 10000000
round 2-receiver receiver 10200000 --winger "$out/1-winger/winger.pt"
round 3-winger winger 10400000 --receiver "$out/2-receiver/receiver.pt"
round 4-receiver receiver 10600000 --winger "$out/3-winger/winger.pt"
