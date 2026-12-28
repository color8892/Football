.PHONY: build demo view check python-check accept-a1
build:
	cargo build --release --locked -p football-cli

demo: build
	target/release/football-cli --replay client/godot/demo.json >/dev/null
	target/release/football-cli --jump-ms 500 --replay client/godot/early.json >/dev/null
	target/release/football-cli --jump-ms 850 --replay client/godot/late.json >/dev/null
	for kind in driven lofted low inswing outswing; do \
		target/release/football-cli --preset $$kind --replay client/godot/$$kind.json >/dev/null || exit 1; \
	done

view: motion demo duels
	godot --path client/godot

check: motion demo
	cargo test --locked
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 20s godot --headless --disable-render-loop --path client/godot -- --check

python-check: build
	cargo build --locked --release -p football-python
	ln -sf libfootball_sim.so target/release/football_sim.so
	PYTHONPATH=target/release python3 training/check.py
	PYTHONPATH=target/release python3 training/check_env.py

accept-a1: check python-check
	python3 tools/accept_a1.py

.PHONY: duels view-a2 accept-a2
duels: build
	for kind in shield intercept race aerial; do \
		target/release/football-cli --duel $$kind --replay client/godot/$$kind.json >/dev/null || exit 1; \
	done
	target/release/football-cli --duel shield --preset driven --replay client/godot/deflection.json >/dev/null

view-a2: motion duels demo
	godot --path client/godot -- res://shield.json

accept-a2: duels accept-a1
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 20s godot --headless --disable-render-loop --path client/godot -- --check res://shield.json res://intercept.json res://race.json res://aerial.json res://deflection.json
	python3 tools/accept_a2.py

.PHONY: motion view-a3
motion: client/godot/motion.bin

client/godot/motion.bin: tools/bake_motion.gd tools/bake_motion.sh Locomotion\ Pack.zip Soccer\ Game\ Pack.zip
	sh tools/bake_motion.sh

# Optional: only with the local character model.
ifneq ($(wildcard Ch38_nonPBR.fbx),)
motion: client/godot/player.scn
endif

client/godot/player.scn: tools/bake_player.gd tools/bake_player.sh Ch38_nonPBR.fbx
	sh tools/bake_player.sh

# Every clip of the pack has to be used by some real match.
.PHONY: accept-motion
accept-motion: build motion
	python3 tools/accept_motion.py

view-a3: motion duels demo
	godot --path client/godot -- res://race.json --close

.PHONY: accept-a3
accept-a3: motion demo duels
	python3 tools/accept_a3.py

.PHONY: ground view-a4 accept-a4
ground: build
	for kind in dribble sprint turn trap shield; do \
		target/release/football-cli --ground $$kind --replay client/godot/a4-$$kind.json >/dev/null || exit 1; \
	done

view-a4: motion ground demo duels
	godot --path client/godot -- res://a4-dribble.json --close

accept-a4: motion ground python-check
	cargo test --locked
	python3 tools/accept_a4.py

.PHONY: passes view-a5 accept-a5
passes: build
	for kind in short long cross driven lofted inswing outswing cutback; do \
		target/release/football-cli --pass $$kind --replay client/godot/a5-$$kind.json >/dev/null || exit 1; \
	done

view-a5: motion passes ground demo duels
	godot --path client/godot -- res://a5-cross.json

accept-a5: passes accept-a4
	python3 tools/accept_a5.py

.PHONY: shots view-a6 accept-a6
shots: build
	for kind in place power curl low volley halfvolley; do \
		target/release/football-cli --shot $$kind --replay client/godot/a6-$$kind.json >/dev/null || exit 1; \
	done
	target/release/football-cli --shot power --pressure 1 --replay client/godot/a6-pressure.json >/dev/null
	target/release/football-cli --shot power --aim-deg 13 --replay client/godot/a6-post.json >/dev/null

view-a6: motion shots passes ground demo duels
	godot --path client/godot -- res://a6-place.json

accept-a6: shots accept-a5
	python3 tools/accept_a6.py

A7 = near far smash glance layoff dive clearance contest deny
A8 = poke intercept slide block
A9 = catch parry punch claim spill rush
A10 = sequence scramble
.PHONY: plays view-a7 view-a8 view-a9 view-a10
plays: build
	for kind in $(A7) $(A8) $(A9) $(A10); do \
		target/release/football-cli --play $$kind --replay client/godot/play-$$kind.json >/dev/null || exit 1; \
	done
	target/release/football-cli --play sequence --grip 0 --replay client/godot/play-loose.json >/dev/null

view-a7: motion plays
	godot --path client/godot res://play.tscn -- res://play-near.json
view-a8: motion plays
	godot --path client/godot res://play.tscn -- res://play-slide.json
view-a9: motion plays
	godot --path client/godot res://play.tscn -- res://play-parry.json
view-a10: motion plays
	godot --path client/godot res://play.tscn -- res://play-sequence.json

.PHONY: accept-a7 accept-a8 accept-a9 accept-a10
accept-a7 accept-a8 accept-a9: plays motion python-check
	python3 tools/accept_play.py $(@:accept-a%=%)
accept-a10: plays accept-a6
	python3 tools/accept_play.py

.PHONY: teams view-a11 accept-a11
teams: build
	for kind in box break recycle wide; do \
		target/release/football-cli --play $$kind --replay client/godot/play-$$kind.json >/dev/null || exit 1; \
	done

view-a11: motion teams
	godot --path client/godot res://play.tscn -- res://play-box.json

accept-a11: motion teams python-check
	cargo test --locked
	python3 tools/accept_play.py 11

.PHONY: matches view-7 view-11 view-a12 view-a13 view-a14 view-a15 accept-a12 accept-a13 accept-a14 accept-a15
matches: build
	target/release/football-cli --match 7 --replay client/godot/match-7.json >/dev/null
	target/release/football-cli --match 11 --blue counter --red balanced --replay client/godot/match-11.json >/dev/null
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin client/godot/match-7.json client/godot/match-11.json >/dev/null

# Recorded running for full matches. Reads about 14 MB of the 100STYLE dataset
# (CC BY 4.0) from Zenodo the first time. Without it the older gait plays.
.PHONY: gait
gait: motion build
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --path client/godot --script "$(CURDIR)/tools/dump_loops.gd" -- "$(CURDIR)/target/mocap/loops.json"
	python3 tools/bake_gait.py target/mocap/loops.json target/gait.bin

# Any replay: make poses REPLAY=target/demo.json
.PHONY: poses
poses: build
	target/release/football-motion target/gait.bin $(REPLAY)

view-7 view-a12: matches motion
	godot --path client/godot res://match_pitch.tscn -- res://match-7.json

view-11 view-a13 view-a14 view-a15: matches motion
	godot --path client/godot res://match_pitch.tscn -- res://match-11.json

accept-a12 accept-a13 accept-a14 accept-a15: accept-match
.PHONY: accept-match
accept-match: matches motion python-check
	cargo test --locked
	python3 tools/accept_match.py

.PHONY: accept-a15.5
accept-a15.5: accept-match
	python3 tools/accept_realism.py

# Seeded 11v11 batch. Fails while any pairing is outside its target range.
.PHONY: balance
balance: build
	python3 tools/balance.py

# One policy for all eleven players: copy the built-in tactics, then improve by
# playing. Needs PyTorch; a GPU makes it practical.
.PHONY: train
train: build
	cargo build --locked --release -p football-python
	ln -sf libfootball_sim.so target/release/football_sim.so
	PYTHONPATH=target/release python3 training/train.py imitate --iterations 220 --updates 120 --out target/policy.pt
	PYTHONPATH=target/release python3 training/train.py improve --policy target/policy.pt --count 384 --iterations 140 --out target/better.pt
	PYTHONPATH=target/release python3 training/train.py evaluate --policy target/better.pt --seconds 300

# Penalty takers and keepers who learn from each other. No GPU needed.
.PHONY: penalties
penalties: build
	cargo build --locked --release -p football-python
	ln -sf libfootball_sim.so target/release/football_sim.so
	PYTHONPATH=target/release python3 training/penalties.py train
	PYTHONPATH=target/release python3 training/penalties.py shootout --blue ai --red ai --out target/shootout.json

# The front page: watch the matches on this computer or play a new one.
.PHONY: play
play: build motion
	cargo build --locked --release -p football-motion
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://home.tscn
