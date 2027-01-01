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

.PHONY: motion-cli
motion-cli:
	cargo build --locked --release -p football-motion

# Every clip of the pack has to be used by some real match.
.PHONY: accept-motion
accept-motion: build motion motion-cli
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
matches: build motion-cli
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
poses: motion-cli
	target/release/football-motion target/gait.bin $(REPLAY)

view-7 view-a12: matches motion
	godot --path client/godot res://match_pitch.tscn -- res://match-7.json

view-11 view-a13 view-a14 view-a15: matches motion
	godot --path client/godot res://match_pitch.tscn -- res://match-11.json

accept-a12 accept-a13 accept-a14 accept-a15: accept-match
.PHONY: accept-match
accept-match: matches motion python-check
	cargo test --release --locked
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

.PHONY: aerial-demo view-a34 accept-a34
aerial-demo: motion motion-cli
	cargo build --locked --release -p football-python
	ln -sf libfootball_sim.so target/release/football_sim.so
	PYTHONPATH=training:target/release python3 tools/aerial_demo.py
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin target/a34/headers.json

view-a34: aerial-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a34/headers.json" --aerial

accept-a34: aerial-demo
	cargo test --locked -p football-motion --lib
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 30s godot --headless --path client/godot --script "$(CURDIR)/tools/check_aerial.gd" -- "$(CURDIR)/target/a34/headers.json"
	[ ! -f target/gait.bin ] || XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 30s godot --headless --path client/godot --script "$(CURDIR)/tools/check_aerial.gd" -- "$(CURDIR)/target/a34/headers.json" --recorded

# Keep the network experiment separate from the usual clips and replay poses.
.PHONY: motionbricks view-motionbricks
motionbricks: aerial-demo
	[ -f target/motionbricks/.ready ] && [ -x target/motionbricks/.venv/bin/python ] || sh tools/motionbricks/setup.sh
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --path client/godot --script "$(CURDIR)/tools/dump_loops.gd" -- "$(CURDIR)/target/motionbricks/loops.json"
	target/motionbricks/.venv/bin/python -B tools/motionbricks/check.py --source target/motionbricks/loops.json
	target/motionbricks/.venv/bin/python tools/motionbricks/inbetween.py --source target/motionbricks/loops.json
	python3 tools/bake_gait.py target/motionbricks/preview.json target/motionbricks/preview.bin
	cp target/a34/headers.json target/motionbricks/headers.json
	target/release/football-motion target/motionbricks/preview.bin target/motionbricks/headers.json
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 30s godot --headless --path client/godot --script "$(CURDIR)/tools/check_aerial.gd" -- "$(CURDIR)/target/motionbricks/headers.json" --recorded

view-motionbricks: motionbricks
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/motionbricks/headers.json" --aerial

.PHONY: contact-demo accept-a35 view-a35 view-shield
contact-demo: build aerial-demo
	PYTHONPATH=training:target/release python3 tools/aerial_demo.py --dive
	target/release/football-cli --match 11 --seconds 60 --blue counter --red balanced --seed 0 --legacy-physics --replay target/a35/pressure.json >/dev/null
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin target/a35/pressure.json target/a35/dive.json

view-a35: contact-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a35/dive.json" --aerial

view-shield: contact-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a35/pressure.json" --shield

CONTACT_CHECK = XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 45s godot --headless --path client/godot --script "$(CURDIR)/tools/check_contact.gd" -- "$(CURDIR)/target/a35/pressure.json" "$(CURDIR)/target/a34/headers.json" "$(CURDIR)/target/a35/dive.json"
accept-a35: contact-demo
	cargo test --locked --release -p football-core game::dive::
	$(CONTACT_CHECK)
	[ ! -f target/gait.bin ] || $(CONTACT_CHECK) --recorded
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 30s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a35/dive.json" --check

.PHONY: open-crosses view-a36 accept-a36
A36 ?= dive
OPEN_PLAYS := stand jump chest dive
open-crosses: build motion motion-cli
	mkdir -p target/a36
	@set -e; for scene in "stand 177 61" "jump 326 15" "chest 299 26" "dive 562 28"; do \
		set -- $$scene; \
		target/release/football-cli --match 11 --seconds 300 --blue wide --red wide \
			--seed "$$2" --from "$$3" --length 7 --replay "target/a36/$$1.json" >/dev/null; \
	done
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin $(foreach name,$(OPEN_PLAYS),target/a36/$(name).json)

view-a36: open-crosses
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a36/$(A36).json" --aerial

accept-a36: open-crosses
	cargo test --release --locked -p football-core game::aerial::
	@set -e; export XDG_DATA_HOME="$(CURDIR)/target/godot-data"; for name in $(OPEN_PLAYS); do \
		path="$(CURDIR)/target/a36/$$name.json"; \
		for mode in basic recorded; do \
			flag=""; if [ "$$mode" = recorded ]; then [ -f target/gait.bin ] || continue; flag=--recorded; fi; \
			timeout 30s godot --headless --path client/godot --script "$(CURDIR)/tools/check_aerial.gd" -- "$$path" --contacts --open-play $$flag; \
		done; \
		timeout 45s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$$path" --check; \
	done

# A37–A40. The fixed-seed match is independent of the optional motion bank.
.PHONY: movement-demo view-a40 accept-a40
movement-demo: build motion motion-cli
	mkdir -p target/a40
	target/release/football-cli --match 11 --seconds 60 --seed 0 --blue counter --red balanced --legacy-physics --replay target/a40/pressure.json >/dev/null
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin target/a40/pressure.json

view-a40: movement-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a40/pressure.json" --movement

CHECK_MOVEMENT = XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --path client/godot --script "$(CURDIR)/tools/check_kinematics.gd" -- "$(CURDIR)/target/a40/pressure.json" --pressure
accept-a40: movement-demo
	cargo test --release --locked -p football-motion
	$(CHECK_MOVEMENT)
	@if [ -f target/gait.bin ]; then $(CHECK_MOVEMENT) --recorded; else echo 'No target/gait.bin. Run make gait for recorded playback checks.'; fi
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 30s godot --headless --path client/godot --script "$(CURDIR)/tools/check_movement_gallery.gd" -- "$(CURDIR)/target/a40/pressure.json" --movement

.PHONY: view-a44 view-landing accept-a44
view-a44: movement-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a40/pressure.json" --body

view-landing: aerial-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a34/headers.json" --landing

PHYSICAL_CHECK = XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --path client/godot --script "$(CURDIR)/tools/$(1).gd" --
BODY_CHECK = $(call PHYSICAL_CHECK,$(1)) "$(CURDIR)/target/a40/pressure.json"
accept-a44: movement-demo aerial-demo
	cargo test --release --locked -p football-core --lib game::reaction::
	cargo test --release --locked -p football-motion
	$(call BODY_CHECK,check_duel_pose)
	$(call BODY_CHECK,check_body) "$(CURDIR)/target/a34/headers.json"
	@if [ -f target/gait.bin ]; then \
		$(call BODY_CHECK,check_duel_pose) --recorded && \
		$(call BODY_CHECK,check_body) "$(CURDIR)/target/a34/headers.json" --recorded; \
	else echo 'No target/gait.bin. Run make gait for recorded playback checks.'; fi
	$(call BODY_CHECK,check_movement_gallery) --body
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 30s godot --headless --path client/godot --script "$(CURDIR)/tools/check_movement_gallery.gd" -- "$(CURDIR)/target/a34/headers.json" --landing

.PHONY: fall-demo view-a48 view-steps view-air-pair accept-a48
FALL_REPLAYS = "$(CURDIR)/target/a48/fall.json" "$(CURDIR)/target/a48/turn.json"
fall-demo: build motion motion-cli
	mkdir -p target/a48
	target/release/football-cli --match 11 --seconds 300 --seed 9 --blue press --red balanced --from 166 --length 12 --legacy-physics --replay target/a48/fall.json >/dev/null
	target/release/football-cli --match 11 --seconds 300 --seed 9 --blue press --red balanced --from 258 --length 12 --legacy-physics --replay target/a48/turn.json >/dev/null
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin $(FALL_REPLAYS)

view-a48: fall-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a48/fall.json" --falls

view-steps: movement-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a40/pressure.json" --steps

view-air-pair: view-a34

accept-a48: fall-demo movement-demo aerial-demo
	$(call PHYSICAL_CHECK,check_fall) $(FALL_REPLAYS)
	$(call BODY_CHECK,check_recovery_step)
	$(call PHYSICAL_CHECK,check_air_pair) "$(CURDIR)/target/a34/headers.json"
	@if [ -f target/gait.bin ]; then \
		$(call PHYSICAL_CHECK,check_fall) $(FALL_REPLAYS) --recorded && \
		$(call BODY_CHECK,check_recovery_step) --recorded && \
		$(call PHYSICAL_CHECK,check_air_pair) "$(CURDIR)/target/a34/headers.json" --recorded; \
	else echo 'No target/gait.bin. Run make gait for recorded playback checks.'; fi
	$(call BODY_CHECK,check_movement_gallery) --steps
	$(call PHYSICAL_CHECK,check_movement_gallery) "$(CURDIR)/target/a48/fall.json" --falls

.PHONY: balance-demo view-a52 accept-a52
balance-demo: build motion motion-cli
	mkdir -p target/a52
	target/release/football-cli --match 11 --seconds 90 --blue press --red counter --seed 83 --replay target/a52/duels.json >/dev/null
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin target/a52/duels.json >/dev/null

view-a52: balance-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a52/duels.json" --balance

accept-a52: balance-demo aerial-demo
	cargo test --release --locked -p football-core --lib game::tests::balance_
	python3 tools/accept_stability.py
	$(call PHYSICAL_CHECK,check_movement_gallery) "$(CURDIR)/target/a52/duels.json" --balance
	$(call PHYSICAL_CHECK,check_movement_gallery) "$(CURDIR)/target/a34/headers.json" --balance
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a52/duels.json" --check

.PHONY: delivery-demo view-a56 accept-a56
A56 ?= duel
A56_GAMES = duel glance catch punch dive
delivery-demo: build motion motion-cli
	mkdir -p target/a56
	@set -e; for scene in "duel 324 19" "glance 425 195" "catch 117 218" "punch 96 112" "dive 562 28"; do \
		set -- $$scene; \
		target/release/football-cli --match 11 --seconds 300 --blue wide --red wide --seed "$$2" \
			--from "$$3" --length 7 --replay "target/a56/$$1.json" >/dev/null; \
	done
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin $(foreach name,$(A56_GAMES),target/a56/$(name).json)

view-a56: delivery-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a56/$(A56).json" --delivery

accept-a56: delivery-demo
	cargo test --release --locked -p football-core --lib -- game::air_balance:: game::heading:: game::delivery:: game::high_ball:: game::aerial:: --nocapture
	python3 tools/accept_delivery.py
	@set -e; for name in $(A56_GAMES); do \
		path="$(CURDIR)/target/a56/$$name.json"; \
		$(call PHYSICAL_CHECK,check_delivery) "$$path" --delivery --no-poses; \
		[ ! -f target/gait.bin ] || $(call PHYSICAL_CHECK,check_delivery) "$$path" --delivery; \
		XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$$path" --check; \
	done

.PHONY: landing-demo view-a57 view-a58 view-a59 view-a60 accept-a57 accept-a58 accept-a59 accept-a60
A57 ?= catch
A58 ?= duel
A59 ?= 16
A60 ?= glance
A59_FILES = "$(CURDIR)/target/a59/header16.json" "$(CURDIR)/target/a59/header188.json"
A57_FILES = "$(CURDIR)/target/a56/catch.json" "$(CURDIR)/target/a56/punch.json"
A58_FILES = "$(CURDIR)/target/a56/duel.json" "$(CURDIR)/target/a56/glance.json" "$(CURDIR)/target/a56/dive.json" "$(CURDIR)/target/a36/stand.json"
landing-demo: motion motion-cli
	cargo build --locked --release -p football-python
	ln -sf libfootball_sim.so target/release/football_sim.so
	PYTHONPATH=training:target/release python3 tools/aerial_demo.py --landing 16
	PYTHONPATH=training:target/release python3 tools/aerial_demo.py --landing 188
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin $(A59_FILES)
view-a57: delivery-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a56/$(A57).json" --delivery
view-a58: delivery-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a56/$(A58).json" --delivery
view-a59: landing-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a59/header$(A59).json" --air-landing
view-a60: delivery-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a56/$(A60).json" --box-runs
accept-a57: delivery-demo
	$(call PHYSICAL_CHECK,check_keeper_air) $(A57_FILES)
	[ ! -f target/gait.bin ] || $(call PHYSICAL_CHECK,check_keeper_air) $(A57_FILES) --recorded
accept-a58: delivery-demo open-crosses
	$(call PHYSICAL_CHECK,check_neck) $(A58_FILES)
	[ ! -f target/gait.bin ] || $(call PHYSICAL_CHECK,check_neck) $(A58_FILES) --recorded
accept-a59: landing-demo
	$(call PHYSICAL_CHECK,check_air_landing) $(A59_FILES)
	[ ! -f target/gait.bin ] || $(call PHYSICAL_CHECK,check_air_landing) $(A59_FILES) --recorded
	@set -e; for path in $(A59_FILES); do \
		XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$$path" --check; \
	done
accept-a60: accept-a56 accept-a57 accept-a58 accept-a59
	cargo test --release --locked -p football-core --lib game::box_play::
	$(call PHYSICAL_CHECK,check_box_view) "$(CURDIR)/target/a56/glance.json" --box-runs
	$(call PHYSICAL_CHECK,check_box_view) "$(CURDIR)/target/a56/dive.json" --box-runs

# A61–68. The match and the standard gait bank are kept independent of the
# optional local neural transitions. Each bank gets its own POSE1 sidecar.
.PHONY: stride-demo view-a68 accept-a68 accept-a67 view-a67
STRIDE_REPLAY = "$(CURDIR)/target/a68/field.json"
stride-demo: build motion motion-cli
	mkdir -p target/a68
	target/release/football-cli --match 11 --seconds 300 --blue press --red counter --seed 0 --from 0 --length 30 --replay $(STRIDE_REPLAY) >/dev/null
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin $(STRIDE_REPLAY)

view-a68: stride-demo
	godot --path client/godot res://match_pitch.tscn -- $(STRIDE_REPLAY) --stride

accept-a68: stride-demo accept-a40 delivery-demo
	@set -e; for mode in --no-poses --recorded; do \
		if [ "$$mode" = --recorded ]; then \
			if [ ! -f target/gait.bin ]; then echo "Recorded gait unavailable. Run make gait for the recorded checks."; continue; fi; \
			view=""; \
		else view=--no-poses; fi; \
		$(call PHYSICAL_CHECK,check_chain) $(STRIDE_REPLAY) "$$mode"; \
		$(call BODY_CHECK,check_foot_lock) "$$mode"; \
		$(call PHYSICAL_CHECK,check_warp) "$(CURDIR)/target/a56/glance.json" "$$mode"; \
		$(call PHYSICAL_CHECK,check_movement_gallery) $(STRIDE_REPLAY) --stride $$view; \
		XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- $(STRIDE_REPLAY) --check $$view; \
	done

# Requires the local SOMA weights and Python environment (tools/motionbricks).
accept-a67: stride-demo
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --path client/godot --script "$(CURDIR)/tools/dump_loops.gd" -- "$(CURDIR)/target/motionbricks/loops.json"
	target/motionbricks/.venv/bin/python -B tools/motionbricks/transitions.py --check --require-model
	python3 tools/bake_gait.py target/motionbricks/transitions.json target/motionbricks/transitions.bin
	cp $(STRIDE_REPLAY) target/a68/bricks.json
	target/release/football-motion target/motionbricks/transitions.bin target/a68/bricks.json
	$(call PHYSICAL_CHECK,check_chain) "$(CURDIR)/target/a68/bricks.json" --recorded --bricks
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a68/bricks.json" --check

view-a67: accept-a67
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a68/bricks.json" --stride

# A69–75. Physics runs in Rust, including when no frames are recorded.
.PHONY: active-demo view-a75 accept-a75
A75 ?= h15
ACTIVE_FILES = $(foreach name,fall cross h15,"$(CURDIR)/target/a75/$(name).json")
active-demo: build motion motion-cli
	cargo build --release --locked -p football-python
	ln -sf libfootball_sim.so target/release/football_sim.so
	PYTHONPATH=training:target/release python3 tools/accept_active.py --generate
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin $(ACTIVE_FILES)

view-a75: active-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a75/$(A75).json" $(if $(filter cross,$(A75)),--delivery,--live-body)

accept-a75: active-demo
	cargo test --release --locked -p football-core --lib game::active::
	PYTHONPATH=training:target/release python3 tools/accept_active.py
	@set -e; for mode in --no-poses --recorded; do \
		if [ "$$mode" = --recorded ] && [ ! -f target/gait.bin ]; then echo "Run make gait for recorded checks."; continue; fi; \
		$(call PHYSICAL_CHECK,check_live_body) $(ACTIVE_FILES) "$$mode"; \
		$(call PHYSICAL_CHECK,check_movement_gallery) "$(CURDIR)/target/a75/h15.json" --live-body "$$mode"; \
		for path in $(ACTIVE_FILES); do \
			XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$$path" --check "$$mode"; \
		done; \
	done

# A76–91. The native simulator never requires a renderer or a motion bank.
.PHONY: full-demo view-a91 accept-a91
A91 ?= goal
FULL_CROSSES = goal wide save catch punch low half
FULL_FILES = $(foreach name,$(FULL_CROSSES) fall crowd,"$(CURDIR)/target/a91/$(name).json")
full-demo: build motion motion-cli
	cargo build --release --locked -p football-python
	ln -sf libfootball_sim.so target/release/football_sim.so
	PYTHONPATH=training:target/release python3 tools/accept_full.py --generate
	[ ! -f target/gait.bin ] || target/release/football-motion target/gait.bin $(FULL_FILES)

view-a91: full-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a91/$(A91).json" $(if $(filter $(A91),$(FULL_CROSSES)),--delivery,--full-body)

accept-a91: full-demo
	cargo test --release --locked -p football-core --lib -- $(foreach part,full articulation traction limbs active box_play delivery aerial dive heading high_ball goalkeeper,game::$(part)::)
	PYTHONPATH=training:target/release python3 tools/accept_full.py
	@set -e; for mode in --no-poses --recorded; do \
		if [ "$$mode" = --recorded ] && [ ! -f target/gait.bin ]; then echo "Run make gait for recorded checks."; continue; fi; \
		$(call PHYSICAL_CHECK,check_full_body) $(FULL_FILES) "$$mode"; \
		$(call PHYSICAL_CHECK,check_movement_gallery) "$(CURDIR)/target/a91/save.json" --full-body "$$mode"; \
		for name in $(FULL_CROSSES); do \
			$(call PHYSICAL_CHECK,check_delivery) "$(CURDIR)/target/a91/$$name.json" --delivery "$$mode"; \
		done; \
		for name in crowd save fall; do \
			XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a91/$$name.json" --check "$$mode"; \
		done; \
	done

# A92–A99. Native batch acceptance does not require Godot, a GPU, or local assets.
.PHONY: realism-build realism-demo view-a99 accept-a99-core accept-a99 accept-a99-full
A99 ?= catch
A99_JOBS ?= 4
REALISM_FILES = $(foreach name,duel catch flick spill crowd,"$(CURDIR)/target/a99/$(name).json")
REALISM_BANK ?= $(firstword $(wildcard target/motionbricks/transitions.bin target/gait.bin))
REALISM_PY = PYTHONPATH=training:target/release OPENBLAS_NUM_THREADS=1 python3 -B

realism-build:
	cargo build --locked --release -p football-cli -p football-python
	ln -sf libfootball_sim.so target/release/football_sim.so

realism-demo: realism-build motion motion-cli
	$(REALISM_PY) tools/realism_gallery.py
	@if [ -n "$(REALISM_BANK)" ]; then target/release/football-motion "$(REALISM_BANK)" $(REALISM_FILES); fi

view-a99: realism-demo
	godot --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a99/$(A99).json" --full-body $(if $(REALISM_BANK),,--no-poses)

accept-a99-core: realism-build
	cargo test --release --locked -p football-core --lib -- $(foreach part,realism_tests traction limbs box_play heading goalkeeper,game::$(part)::)
	python3 -B -m unittest tools.test_analyze_realism tools.test_accept_a99
	$(REALISM_PY) tools/accept_a99.py --jobs $(A99_JOBS)

accept-a99: accept-a99-core realism-demo
	cargo test --release --locked -p football-motion --lib
	@set -e; for mode in --no-poses $(if $(REALISM_BANK),--recorded); do \
		$(call PHYSICAL_CHECK,check_realism) $(REALISM_FILES) "$$mode"; \
		$(call PHYSICAL_CHECK,check_full_body) $(REALISM_FILES) "$$mode"; \
		XDG_DATA_HOME="$(CURDIR)/target/godot-data" timeout 60s godot --headless --disable-render-loop --path client/godot res://match_pitch.tscn -- "$(CURDIR)/target/a99/catch.json" --check "$$mode"; \
	done

accept-a99-full: realism-build
	$(REALISM_PY) tools/accept_a99.py --full --jobs $(A99_JOBS)

# A100–A107. The live scene can run without a local animation pack.
.PHONY: live accept-a107-core accept-a107 accept-a107-full
A107_JOBS ?= 4
live: build
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://live_match.tscn

accept-a107-core: realism-build
	cargo test --release --locked -p football-core --lib -- game::live:: game::tempo::
	python3 -B tools/accept_a107.py
	python3 -B -m unittest tools.test_compare_tempo
	$(REALISM_PY) training/check_env.py
	python3 -B tools/compare_tempo.py --jobs $(A107_JOBS)

accept-a107: accept-a107-core
	$(call PHYSICAL_CHECK,check_live_input)
	$(call PHYSICAL_CHECK,check_live_match)

accept-a107-full: build
	python3 -B tools/compare_tempo.py --full --jobs $(A107_JOBS)

# A108–A115. Start with possession on either wing, no motion bank required.
# AERIAL=1 plays with the recommended aerial reads, another number with that set.
AERIAL_FLAG = $(if $(filter-out 0,$(AERIAL)),--aerial-ai$(if $(filter-out 1,$(AERIAL)),=$(AERIAL)))
.PHONY: live-cross accept-a115-core accept-a115
WING ?= right
live-cross: build
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://live_cross.tscn -- $(if $(filter left,$(WING)),--left) $(if $(filter 1,$(COMPOSURE)),--composure,$(if $(filter 1,$(REALISM)),--realism-pass,$(if $(filter 1,$(TUNED)),--match-tuning))) $(AERIAL_FLAG)

accept-a115-core: build
	cargo test --release --locked -p football-core --lib -- game::live:: game::delivery:: game::carry_inertia:: game::aerial::shoulder::
	python3 -B tools/accept_a107.py
	python3 -B tools/accept_a115.py
	python3 -B tools/check_live_duels.py

accept-a115: accept-a115-core
	PYTHONPATH=tools python3 -B -c 'from pathlib import Path; from accept_a107 import play; play(11, 12, Path("target/a115/run.json"))'
	$(call PHYSICAL_CHECK,check_live_input)
	$(call PHYSICAL_CHECK,check_live_camera) --simple
	$(call PHYSICAL_CHECK,check_live_motion) "$(CURDIR)/target/a115/run.json"
	$(call PHYSICAL_CHECK,check_live_motion) "$(CURDIR)/target/a115/run.json" --no-live-motion
	$(call PHYSICAL_CHECK,check_live_cross) --a115
	$(call PHYSICAL_CHECK,check_live_match)

# A116–A123. Contact physics and delayed recovery of loose balls.
.PHONY: live-contact accept-a123-core accept-a123 accept-a123-full
A123_JOBS ?= 4

live-contact: build
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://live_match.tscn -- --contact-physics

accept-a123-core: realism-build
	cargo test --release --locked -p football-core --lib -- $(foreach part,ankle traction body heading aerial active goalkeeper box_play live,game::$(part)::)
	$(REALISM_PY) training/check_env.py
	python3 -B tools/accept_a123.py
	python3 -B tools/contact_matches.py --jobs $(A123_JOBS)

accept-a123: accept-a123-core
	$(call PHYSICAL_CHECK,check_contact_feedback) "$(CURDIR)/target/a123/contact.json" "$(CURDIR)/target/a123/duel-37.json"
	$(call PHYSICAL_CHECK,check_live_cross)
	$(call PHYSICAL_CHECK,check_live_match) --contact-physics
	$(call PHYSICAL_CHECK,check_live_motion) "$(CURDIR)/target/a123/duel-37.json"

accept-a123-full: build
	python3 -B tools/contact_matches.py --full --jobs $(A123_JOBS)

# A124–A131. Keep earlier command lines and replay fixtures available.
.PHONY: live-tuned accept-a131-core accept-a131 accept-a131-full
A131_JOBS ?= 4
live-tuned: build
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://live_match.tscn -- --match-tuning

accept-a131-core: realism-build
	cargo test --release --locked -p football-core --lib -- $(foreach part,aerial delivery goalkeeper defence noise tempo box_play touch,game::$(part)::)
	$(REALISM_PY) training/check_env.py
	python3 -B tools/test_accept_a131.py
	python3 -B tools/check_tuned_live.py
	python3 -B tools/accept_a131.py --jobs $(A131_JOBS)

accept-a131: accept-a131-core
	$(call PHYSICAL_CHECK,check_live_match) --match-tuning
	$(call PHYSICAL_CHECK,check_live_cross) --match-tuning
	$(call PHYSICAL_CHECK,check_live_motion) "$(CURDIR)/target/a131/duel-37.json"

accept-a131-full: build
	python3 -B tools/accept_a131.py --full --jobs $(A131_JOBS) $(if $(A131_BASELINE),--baseline "$(A131_BASELINE)")

# A132–A139. Paired audit with independent seeds and optional range checks.
.PHONY: live-realism accept-a139-core accept-a139 accept-a139-full
A139_JOBS ?= 4
live-realism: build
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://live_match.tscn -- --realism-pass

accept-a139-core: realism-build
	cargo test --release --locked -p football-core --lib -- $(foreach part,goalkeeper defence noise tempo rules touch,game::$(part)::)
	$(REALISM_PY) training/check_env.py
	python3 -B -m unittest tools.test_accept_a131 tools.test_realism_audit tools.test_accept_a139
	python3 -B tools/check_tuned_live.py --realism-pass
	python3 -B tools/accept_a139.py --jobs $(A139_JOBS)

accept-a139: accept-a139-core
	$(call PHYSICAL_CHECK,check_live_match) --realism-pass
	$(call PHYSICAL_CHECK,check_live_cross) --realism-pass
	$(call PHYSICAL_CHECK,check_live_motion) "$(CURDIR)/target/a139/duel-37.json"

accept-a139-full: build
	python3 -B tools/accept_a139.py --full --jobs $(A139_JOBS) $(if $(filter 1,$(STRICT)),--strict)

# A140–A155. Fresh holdout seeds, transition and discipline audits.
.PHONY: live-composure accept-a155-core accept-a155 accept-a155-full
A155_JOBS ?= 4
live-composure: build
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://live_match.tscn -- --composure $(AERIAL_FLAG)

accept-a155-core: realism-build
	cargo test --release --locked -p football-core --lib -- $(foreach part,goalkeeper defence tempo pilot law_tests rules referee touch heading aerial::intercept high_ball,game::$(part)::)
	$(REALISM_PY) training/check_env.py
	python3 -B -m unittest tools.test_accept_a131 tools.test_realism_audit tools.test_accept_a139 tools.test_composure_audit tools.test_accept_a155
	python3 -B tools/check_tuned_live.py --composure
	python3 -B tools/accept_a155.py --jobs $(A155_JOBS)

accept-a155: accept-a155-core
	$(call PHYSICAL_CHECK,check_live_match) --composure
	$(call PHYSICAL_CHECK,check_live_cross) --composure
	$(call PHYSICAL_CHECK,check_live_motion) "$(CURDIR)/target/a155/duel-37.json"

accept-a155-full: build
	python3 -B tools/accept_a155.py --full --jobs $(A155_JOBS) $(if $(filter 1,$(STRICT)),--strict)

# A156–A171. All targets run locally. Cloud allocation stays explicit.
.PHONY: accept-a171 bench-a171 colab-bundle audit-a171
A171_DIR ?= target/a171
A171_THREADS ?= 4
A171_PY = PYTHONPATH=training:target/release:$(A171_DIR)/pydeps OMP_NUM_THREADS=1 MKL_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 python3 -B
A171_FIELD = --only 1,2,3,4,5,6,7,8,9,10
A171_WEIGHTS = $(A171_DIR)/colab

accept-a171: realism-build
	$(A171_PY) training/check_env.py
	$(A171_PY) -m unittest discover -s training -p 'test_*.py'
	$(A171_PY) training/curriculum.py --smoke --count 32 --threads 2 --device cuda --out $(A171_DIR)/curriculum --format shell

bench-a171: realism-build
	$(A171_PY) training/throughput.py --device cpu --counts 4,8,16,32 --threads $(A171_THREADS) --steps 32 --warmup 4 --repeats 3 --start header-1 --out $(A171_DIR)/local.json

colab-bundle: realism-build
	python3 -B training/colab/bundle.py $(A171_DIR)/sim.zip

audit-a171: realism-build
	$(A171_PY) training/check_policy.py --policy $(A171_WEIGHTS)/flight.pt --before $(A171_WEIGHTS)/base.pt --out $(A171_DIR)/flight-audit.json
	$(A171_PY) training/check_policy.py --policy $(A171_WEIGHTS)/aerial.pt --before $(A171_WEIGHTS)/flight.pt --out $(A171_DIR)/aerial-audit.json
	$(A171_PY) training/check_policy.py --policy $(A171_WEIGHTS)/team.pt --before $(A171_WEIGHTS)/aerial.pt --out $(A171_DIR)/team-audit.json
	@set -e; for stage in base flight aerial team; do \
		$(A171_PY) training/evaluate_headers.py --policy $(A171_WEIGHTS)/$$stage.pt $(A171_FIELD) --count 16 --seconds 20 --threads $(A171_THREADS) --seed 900001 --device cpu --out $(A171_DIR)/$$stage-headers.json; \
	done
	$(A171_PY) training/evaluate_headers.py --policy $(A171_WEIGHTS)/aerial.pt $(A171_FIELD) --count 16 --seconds 20 --threads $(A171_THREADS) --seed 900001 --device cpu --reflex --out $(A171_DIR)/reflex-headers.json
	$(A171_PY) training/check_selfplay.py --policy $(A171_WEIGHTS)/team.pt --opponent $(A171_WEIGHTS)/aerial.pt $(A171_FIELD) --count 8 --seconds 30 --seed 910001 --threads 2 --out $(A171_DIR)/selfplay.json
	$(A171_PY) training/policy_replay.py --policy $(A171_WEIGHTS)/aerial.pt --start header-1 $(A171_FIELD) --seed 900001 --seconds 12 --out $(A171_DIR)/replays
	$(A171_PY) training/export_policy.py --policy $(A171_WEIGHTS)/aerial.pt --out $(A171_DIR)/aerial.onnx

# A171 optional paired local fine-tuning. Reuses the Colab aerial checkpoint.
.PHONY: receiver-a171
receiver-a171: realism-build
	@set -e; for stage in uniform receiver; do \
		share=0; if [ "$$stage" = receiver ]; then share=0.5; fi; \
		$(A171_PY) training/train.py imitate --policy $(A171_WEIGHTS)/aerial.pt --start header-1,header-2 --seconds 24 --iterations 30 --seed 40171 --memory 5 --batch 512 --updates 20 --count 32 --steps 64 --threads $(A171_THREADS) --composure --device cpu --receiver-share $$share --out $(A171_DIR)/$$stage.pt >$(A171_DIR)/$$stage.log; \
		$(A171_PY) training/check_policy.py --policy $(A171_DIR)/$$stage.pt --before $(A171_WEIGHTS)/aerial.pt --out $(A171_DIR)/$$stage-audit.json; \
	done
	@set -e; for stage in aerial uniform receiver; do \
		input=$(A171_DIR)/$$stage.pt; if [ "$$stage" = aerial ]; then input=$(A171_WEIGHTS)/aerial.pt; fi; \
		$(A171_PY) training/evaluate_headers.py --policy $$input $(A171_FIELD) --count 16 --seconds 20 --threads $(A171_THREADS) --seed 920001 --device cpu --out $(A171_DIR)/$$stage-holdout.json; \
	done
	$(A171_PY) training/export_policy.py --policy $(A171_DIR)/receiver.pt --out $(A171_DIR)/receiver.onnx

# A172–A187. Explicitly offline by default, no remote resources allocated.
.PHONY: accept-a187 collect-a187 fit-a187 rank-a187 recovery-a187
A187_DIR ?= target/a187
A187_SOURCE ?= colab
A187_RANK = $(A187_DIR)/$(A187_SOURCE)/ranking
A187_PY = $(A171_PY)

accept-a187: realism-build
	cargo test --release --locked -p football-core --lib game::env::tests
	$(A187_PY) training/check_env.py
	$(A187_PY) -m unittest discover -s training -p 'test_*.py'

collect-a187: realism-build
	$(A187_PY) training/collect_crosses.py --seed 2870000 --out $(A187_DIR)/train
	$(A187_PY) training/collect_crosses.py --seed 4870000 --fine --out $(A187_DIR)/fine
	$(A187_PY) training/cross_bundle.py merge $(A187_DIR)

fit-a187:
	$(A187_PY) training/cross_learner.py $(A187_DIR)/cross.npz $(A187_DIR)/cpu

rank-a187: realism-build
	$(A187_PY) training/rank_crosses.py $(A187_DIR) --source $(A187_SOURCE)
	$(A187_PY) training/export_cross.py $(A187_RANK)/best.pt $(A187_DIR)/replays-$(A187_SOURCE)
	@if test -f $(A171_WEIGHTS)/aerial.pt; then \
		$(A187_PY) training/compare_receiver.py $(A187_RANK) $(A171_WEIGHTS)/aerial.pt; \
	fi

recovery-a187: realism-build
	@mkdir -p $(A187_DIR)
	@set -e; for name in control second; do \
		bonus=0; if [ "$$name" = second ]; then bonus=0.25; fi; \
		$(A187_PY) training/train.py improve --start corner,attack --policy $(A171_WEIGHTS)/team.pt --count 32 --steps 64 --threads 8 --seed 6800000 --seconds 40 --composure --device cpu --near 12 --lr 0.00005 --anchor 0.03 --epochs 2 --warm 2 --batch 1024 --iterations 32 --rewards second_ball=$$bonus,progress=0.1,headed=0.2 --out $(A187_DIR)/$$name.pt >$(A187_DIR)/$$name.log; \
	done
	$(A187_PY) training/check_recovery.py $(A187_DIR) --base $(A171_WEIGHTS)/team.pt

# A188–A191. Contested crosses: reading, runs, body position and takeoff.
.PHONY: accept-a191 diagnose-a191 holdout-a191 accept-a191-full
A191_DIR ?= target/a191
A191_JOBS ?= 4
A191_SEED ?= 8800000

accept-a191: realism-build
	cargo test --release --locked -p football-core --lib -- $(foreach part,aerial box_play heading pilot env::tests,game::$(part))
	$(A171_PY) training/check_env.py
	$(A171_PY) -m unittest discover -s training -p 'test_service_audit.py'
	python3 -B -m unittest tools.test_accept_a155 tools.test_accept_a191
	$(A171_PY) training/service_cases.py $(A191_DIR)/cases

# Explains every service. Level 3 and 4, built-in AI and the scripted option.
diagnose-a191: realism-build
	$(A171_PY) training/service_audit.py $(A191_DIR)/diagnosis-$(shell date +%Y%m%d-%H%M%S)

# Choose a new seed block after changing any parameter.
holdout-a191: realism-build
	$(A171_PY) training/compare_aerial.py $(A191_DIR)/holdout-$(A191_SEED).json --seed $(A191_SEED)

accept-a191-full: build
	python3 -B tools/accept_a191.py --full --jobs $(A191_JOBS) $(if $(filter 1,$(STRICT)),--strict)

# A192. Header target apart from the run. The core part needs no Godot.
.PHONY: accept-a192-core accept-a192 measure-a192
A195_DIR ?= target/a195

accept-a192-core: realism-build
	cargo test --release --locked -p football-core --lib -- $(foreach part,heading pilot live dive,game::$(part))
	$(A171_PY) training/check_env.py
	$(A171_PY) -m unittest discover -s training -p 'test_aim_headers.py'
	python3 -B tools/check_header_aim.py

accept-a192: accept-a192-core
	$(call PHYSICAL_CHECK,check_live_input)
	$(call PHYSICAL_CHECK,check_live_match) --composure

measure-a192: realism-build
	$(A171_PY) training/aim_headers.py $(A195_DIR)/aims.json --seed 8700000

# A193. Neck, trunk and power of a header, grouped by zone and timing.
.PHONY: accept-a193-core accept-a193 measure-a193
A193_DIR ?= target/a193

accept-a193-core: accept-a192-core
	cargo test --release --locked -p football-core --lib -- game::active
	$(A171_PY) -m unittest discover -s training -p 'test_header_audit.py'

accept-a193: accept-a193-core accept-a192

measure-a193: realism-build
	$(A171_PY) training/header_audit.py $(A193_DIR)/audit.json

# A194. Stance and target of a header, branched from real matches.
.PHONY: accept-a194-core accept-a194 measure-a194
A194_DIR ?= target/a194

accept-a194-core: accept-a193-core
	cargo test --release --locked -p football-core --lib -- game::branch game::aerial
	$(A171_PY) -m unittest discover -s training -p 'test_branch_headers.py'

accept-a194: accept-a194-core accept-a193

# About five minutes on 24 cores.
measure-a194: realism-build
	$(A171_PY) training/branch_headers.py targets $(A194_DIR)/targets.json
	$(A171_PY) training/branch_headers.py options $(A194_DIR)/options.json

# A195. Lay-offs with the head: set-up, across the box and to the far post.
.PHONY: accept-a195-core accept-a195 measure-a195
A195_RELAY_DIR ?= target/a195b

accept-a195-core: accept-a194-core
	$(A171_PY) -m unittest discover -s training -p 'test_relay_headers.py'

accept-a195: accept-a195-core accept-a194

# About a minute on 24 cores.
measure-a195: realism-build
	$(A171_PY) training/relay_headers.py $(A195_RELAY_DIR)/relays.json

# The winger's service (A196). Collecting, fitting and the long
# comparison only run when asked for, on this CPU.
.PHONY: accept-a196 collect-a196 fit-a196 measure-a196
A196_DIR ?= target/a196
accept-a196: realism-build
	cargo test --release --locked -p football-core --lib -- delivery:: live::wing
	$(A171_PY) -m unittest discover -s training -p 'test_winger.py'

collect-a196: realism-build
	$(A171_PY) training/collect_winger.py "$(A196_DIR)/train" --seed 9200000 --count 4000 --matches 1200
	$(A171_PY) training/collect_winger.py "$(A196_DIR)/val" --seed 9300000 --count 1000 --matches 400

fit-a196:
	$(A171_PY) training/fit_winger.py "$(A196_DIR)"

measure-a196: realism-build
	$(A171_PY) training/compare_winger.py practice "$(A196_DIR)" --seed 9400000 --name practice
	$(A171_PY) training/compare_winger.py match "$(A196_DIR)" --seed 23000 --count 20 --threads 4 --name match-0 &\
	$(A171_PY) training/compare_winger.py match "$(A196_DIR)" --seed 23020 --count 20 --threads 4 --name match-1 &\
	$(A171_PY) training/compare_winger.py match "$(A196_DIR)" --seed 23040 --count 20 --threads 4 --name match-2 &\
	$(A171_PY) training/compare_winger.py match "$(A196_DIR)" --seed 23060 --count 20 --threads 4 --name match-3 &\
	$(A171_PY) training/compare_winger.py match "$(A196_DIR)" --seed 23080 --count 20 --threads 4 --name match-4 &\
	wait
	$(A171_PY) training/compare_winger.py merge "$(A196_DIR)" --name match

# Winger and runner in turn (A197). Training and the long comparison only run
# when asked for, on this CPU. Rounds already finished are kept.
.PHONY: accept-a197 train-a197 measure-a197
A197_DIR ?= target/a197
accept-a197: realism-build
	cargo test --release --locked -p football-core --lib -- delivery:: game::heading game::aerial
	$(A171_PY) -m unittest discover -s training -p 'test_pair.py'
	$(A171_PY) -m unittest discover -s training -p 'test_winger.py'

train-a197: realism-build
	$(subst python3 -B,,$(A171_PY)) training/train_pair.sh "$(A197_DIR)/run"

A197_PAIR = --old-winger "$(A196_DIR)/winger.pt" --winger "$(A197_DIR)/run/3-winger/winger.pt" --receiver "$(A197_DIR)/run/4-receiver/receiver.pt"
measure-a197: realism-build
	$(A171_PY) training/compare_pair.py practice "$(A197_DIR)/practice.json" $(A197_PAIR) --seed 10900000 --count 800 --matches 250
	$(A171_PY) training/compare_pair.py match "$(A197_DIR)/match.json" $(A197_PAIR) --seed 23400 --matches 60

# The keeper against crosses that nobody meets (A198). The long comparison
# needs the winger of A196 and only runs when asked for.
.PHONY: accept-a198-keeper measure-a198-keeper
A198_DIR ?= target/a198
A198_WINGER ?= $(A196_DIR)/winger.pt
accept-a198-keeper: realism-build
	cargo test --release --locked -p football-core --lib -- goalkeeper::
	$(A171_PY) -m unittest discover -s training -p 'test_keeper.py'

measure-a198-keeper: realism-build
	$(A171_PY) training/compare_keeper.py practice "$(A198_WINGER)" "$(A198_DIR)/practice.json" --seed 9600000 --count 1000 --matches 300
	$(A171_PY) training/compare_keeper.py match "$(A198_WINGER)" "$(A198_DIR)/match.json" --seed 23200 --matches 60
	$(A171_PY) training/duel_matches.py "$(A198_DIR)/duel.json" 2365 317 --seed 23300 --count 10

# The switch for aerial reads in Godot, from the home page and the command line.
.PHONY: accept-live-aerial
accept-live-aerial: build
	$(call PHYSICAL_CHECK,check_live_aerial)
	$(call PHYSICAL_CHECK,check_live_match) --aerial-ai=317
	$(call PHYSICAL_CHECK,check_live_match)

# Two settings of aerial_ai against each other, sides swapped.
.PHONY: accept-duel measure-duel
DUEL_DIR ?= target/duel
DUEL ?= 317 0
DUEL_SEED ?= 22100

accept-duel: realism-build
	cargo test --release --locked -p football-core --lib -- game::aerial
	$(A171_PY) -m unittest discover -s training -p 'test_duel_matches.py'

# 400 full matches. Use a new seed for every new comparison.
measure-duel: realism-build
	$(A171_PY) training/duel_matches.py $(DUEL_DIR)/duel-$(DUEL_SEED).json $(DUEL) --seed $(DUEL_SEED)

# Winger and runner against many ways to defend a cross (A198). The opponents
# kept back are only for the comparison after training.
.PHONY: accept-a198 train-a198 measure-a198
accept-a198: accept-a198-keeper
	cargo test --release --locked -p football-core --lib -- game::tests:: delivery::
	$(A171_PY) -m unittest discover -s training -p 'test_pool.py'

train-a198: realism-build
	$(subst python3 -B,,$(A171_PY)) training/train_pool.sh "$(A198_DIR)/pool" "$(A197_DIR)/run/4-receiver/receiver.pt"

A198_PAIR = --old-winger "$(A197_DIR)/run/3-winger/winger.pt" --old-receiver "$(A197_DIR)/run/4-receiver/receiver.pt" \
	--winger "$(A198_DIR)/pool/1-winger/winger.pt" --receiver "$(A198_DIR)/pool/2-receiver/receiver.pt"
measure-a198: realism-build
	$(A171_PY) training/compare_pool.py practice held_out "$(A198_DIR)/pool-held-out.json" $(A198_PAIR) --seed 11600000
	$(A171_PY) training/compare_pool.py match held_out "$(A198_DIR)/pool-match.json" $(A198_PAIR) --seed 23500 --matches 60
	$(A171_PY) training/compare_pool.py match usual "$(A198_DIR)/pool-usual.json" $(A198_PAIR) --seed 23600 --matches 60

# What follows the first contact, with three rewards for the second ball (A199).
.PHONY: accept-a199 train-a199 measure-a199
A199_DIR ?= target/a199
A199_PAIR = --winger "$(A197_DIR)/run/3-winger/winger.pt" --receiver "$(A197_DIR)/run/4-receiver/receiver.pt"
accept-a199: realism-build
	cargo test --release --locked -p football-core --lib -- delivery:: box_play:: game::env
	$(A171_PY) -m unittest discover -s training -p 'test_second.py'
	$(A171_PY) -m unittest discover -s training -p 'test_pair.py'

train-a199: realism-build
	$(subst python3 -B,,$(A171_PY)) training/train_second.sh "$(A199_DIR)/run" "$(A197_DIR)/run/3-winger/winger.pt" "$(A197_DIR)/run/4-receiver/receiver.pt"

measure-a199: realism-build
	$(A171_PY) training/compare_second.py practice "$(A199_DIR)/run" "$(A199_DIR)/practice.json" $(A199_PAIR) --seed 12200000
	$(A171_PY) training/compare_second.py match "$(A199_DIR)/run" "$(A199_DIR)/match.json" $(A199_PAIR) --seed 23700 --matches 60
	$(A171_PY) training/compare_second.py match "$(A199_DIR)/run" "$(A199_DIR)/again.json" $(A199_PAIR) --seed 23800 --matches 120 --groups before none won

# The trained winger and runner in live matches (A202, A203). Without trained
# models there is nothing to pack, and the built-in play goes on.
.PHONY: pair live-pair accept-a202 accept-a203-core accept-a203 measure-a203
A202_DIR ?= target/a202
# The champion of A201. PAIR=a200 or PAIR=a197 packs an earlier one.
PAIR ?= a201
PAIR_DIR_a201 = $(or $(A201_DIR),target/a201)/seed-2
PAIR_DIR_a200 = $(or $(A200_DIR),target/a200)/run
PAIR_FROM = $(if $(filter a197,$(PAIR)),"$(A197_DIR)/run/3-winger/winger.pt" "$(A197_DIR)/run/4-receiver/receiver.pt","$(PAIR_DIR_$(PAIR))/winger.pt" "$(PAIR_DIR_$(PAIR))/receiver.pt")
PAIR_MODELS = $(PAIR_FROM) "$(A202_DIR)/pair.bin"
pair: realism-build
	$(A171_PY) training/export_pair.py $(PAIR_MODELS)

live-pair: pair
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://live_cross.tscn -- --pair="$(CURDIR)/$(A202_DIR)/pair.bin" --aerial-ai $(LIVE)

accept-a202: pair
	cargo test --release --locked -p football-core --lib -- game::live:: game::delivery::
	$(A171_PY) -m unittest discover -s training -p 'test_live_pair.py'
	$(A171_PY) training/check_live_pair.py $(PAIR_MODELS) "$(A199_DIR)/run/winger/val" "$(A199_DIR)/run/receiver/val" --out "$(A202_DIR)/check.json"

accept-a203-core: accept-a202

accept-a203: accept-a203-core
	$(call PHYSICAL_CHECK,check_live_pair)
	$(call PHYSICAL_CHECK,check_live_match) --pair --aerial-ai=317
	$(call PHYSICAL_CHECK,check_live_match)

measure-a203: pair
	python3 -B tools/live_pair_cases.py "$(A202_DIR)/pair.bin" target/a203 --replays

# Ten million steps of whole matches in shards that can be resumed (A200).
# Long runs start only by name. The game is frozen so that a rebuild does not mix.
.PHONY: accept-a200 bench-a200 train-a200 measure-a200
A200_DIR ?= target/a200
A200_STEPS ?= 10000000
A200_JOBS ?= 22
A200_PY = PYTHONPATH=$(A200_DIR)/bin python3 -B
A200_PAIR = --winger "$(A197_DIR)/run/3-winger/winger.pt" --receiver "$(A197_DIR)/run/4-receiver/receiver.pt"
A200_OLD = --old-winger "$(A197_DIR)/run/3-winger/winger.pt" --old-receiver "$(A197_DIR)/run/4-receiver/receiver.pt"
$(A200_DIR)/bin/football_sim.so:
	$(MAKE) realism-build
	mkdir -p $(A200_DIR)/bin
	cp target/release/football_sim.so $@

accept-a200: realism-build
	$(A171_PY) -m unittest discover -s training -p 'test_closed.py'

bench-a200: $(A200_DIR)/bin/football_sim.so
	$(A200_PY) training/bench_closed.py --workers 1 12 $(A200_JOBS)

train-a200: $(A200_DIR)/bin/football_sim.so
	$(A200_PY) training/collect_closed.py "$(A200_DIR)/run/train" $(A200_PAIR) --steps $(A200_STEPS) --seed 12600000 --workers $(A200_JOBS)
	$(A200_PY) training/collect_closed.py "$(A200_DIR)/run/val" $(A200_PAIR) --steps 1000000 --seed 12700000 --workers $(A200_JOBS)
	$(A200_PY) training/fit_closed.py "$(A200_DIR)/run" --old "$(A199_DIR)/run" --base-winger "$(A197_DIR)/run/3-winger/winger.pt" --base-receiver "$(A197_DIR)/run/4-receiver/receiver.pt"

measure-a200: $(A200_DIR)/bin/football_sim.so
	$(A200_PY) training/compare_pool.py practice every "$(A200_DIR)/practice.json" $(A200_OLD) --winger "$(A200_DIR)/run/winger.pt" --receiver "$(A200_DIR)/run/receiver.pt" --seed 12800000 --count 70 --matches 24
	$(A200_PY) training/compare_pool.py match every "$(A200_DIR)/match.json" $(A200_OLD) --winger "$(A200_DIR)/run/winger.pt" --receiver "$(A200_DIR)/run/receiver.pt" --seed 24100 --matches 240
	$(A200_PY) training/compare_pool.py match every "$(A200_DIR)/again.json" $(A200_OLD) --winger "$(A200_DIR)/run/winger.pt" --receiver "$(A200_DIR)/run/receiver.pt" --seed 24400 --matches 240

# Three independent repetitions of A200 and earlier versions against each other (A201).
.PHONY: accept-a201 train-a201 league-a201
A201_DIR ?= target/a201
A201_VALIDATE ?= 25800
A201_TEST ?= 26800
accept-a201: realism-build
	$(A171_PY) -m unittest discover -s training -p 'test_league.py'

train-a201: $(A200_DIR)/bin/football_sim.so
	$(subst python3 -B,,$(A200_PY)) sh training/train_seeds.sh "$(A201_DIR)" "$(A199_DIR)/run" "$(A197_DIR)/run/3-winger/winger.pt" "$(A197_DIR)/run/4-receiver/receiver.pt" $(A200_STEPS) $(A200_JOBS)

league-a201: $(A200_DIR)/bin/football_sim.so
	$(A200_PY) training/league.py validate "$(A201_DIR)/validate.json" --seed $(A201_VALIDATE) --seeds 20 --workers $(A200_JOBS) --old "$(A199_DIR)/run" \
		--entrant built-in - - --entrant A196 target/a196/direct-goals/winger.pt - \
		--entrant A197 "$(A197_DIR)/run/3-winger/winger.pt" "$(A197_DIR)/run/4-receiver/receiver.pt" \
		--entrant A198 target/a198/pool/1-winger/winger.pt target/a198/pool/2-receiver/receiver.pt \
		--entrant "seed 1" "$(A200_DIR)/run/winger.pt" "$(A200_DIR)/run/receiver.pt" \
		--entrant "seed 2" "$(A201_DIR)/seed-2/winger.pt" "$(A201_DIR)/seed-2/receiver.pt" \
		--entrant "seed 3" "$(A201_DIR)/seed-3/winger.pt" "$(A201_DIR)/seed-3/receiver.pt"
	$(A200_PY) training/league.py test "$(A201_DIR)/test.json" --league "$(A201_DIR)/validate.json" --seed $(A201_TEST) --seeds 50 --workers $(A200_JOBS)

# Leading the ball with an opponent close, in the attacking half (A205).
# Collecting and the long comparison only run when asked for, on this CPU.
.PHONY: carry live-carry accept-a205-core accept-a205 collect-a205 fit-a205 measure-a205
A205_DIR ?= target/a205
carry: realism-build
	$(A171_PY) training/export_carrier.py "$(A205_DIR)/model/carrier.pt" "$(A205_DIR)/carry.bin"

# With the trained crosses and the defenders of A204, as measured.
live-carry: pair carry
	XDG_DATA_HOME="$(CURDIR)/target/godot-data" godot --path client/godot res://live_match.tscn -- --pair="$(CURDIR)/$(A202_DIR)/pair.bin" \
		--dribble="$(CURDIR)/$(A205_DIR)/carry.bin" --aerial-ai --square-up $(LIVE)

accept-a205-core: realism-build
	cargo test --release --locked -p football-core --lib -- delivery:: game::live:: game::env
	$(A171_PY) -m unittest discover -s training -p 'test_carrier.py'

# Needs the packed model.
accept-a205: accept-a205-core build
	$(call PHYSICAL_CHECK,check_live_dribble)
	$(call PHYSICAL_CHECK,check_live_match) --dribble --aerial-ai=317
	$(call PHYSICAL_CHECK,check_live_match)

collect-a205: realism-build
	mkdir -p "$(A205_DIR)/front"
	$(A171_PY) training/lead_ceiling.py "$(A205_DIR)/front/train.npz" --seed 16000000 --minutes 4.6 --shakes 2 --horizon 4 --deep .33
	$(A171_PY) training/lead_ceiling.py "$(A205_DIR)/front/fresh.npz" --seed 16200000 --minutes 1.2 --shakes 4 --horizon 4 --deep .33

fit-a205:
	$(A171_PY) training/fit_carrier.py "$(A205_DIR)/front/train.npz" "$(A205_DIR)/front/fresh.npz" "$(A205_DIR)/model"

measure-a205: carry
	$(A171_PY) training/compare_carrier.py "$(A205_DIR)/carry.bin" "$(A205_DIR)/match.json" $(A204_PAIR) --seed 29200 --matches 160

# Defenders turn to a cross before they jump, and the measurements that led there (A204).
.PHONY: accept-a204 measure-a204
A204_DIR ?= target/a204
A204_PAIR = --winger "$(PAIR_DIR_a201)/winger.pt" --receiver "$(PAIR_DIR_a201)/receiver.pt"
accept-a204: build realism-build
	cargo test --release --locked -p football-core --lib -- game::box_play:: game::delivery::
	$(call PHYSICAL_CHECK,check_live_aerial)
	$(call PHYSICAL_CHECK,check_live_match) --aerial-ai=317 --square-up
	$(call PHYSICAL_CHECK,check_live_match)

measure-a204: realism-build
	mkdir -p $(A204_DIR)
	$(A171_PY) training/wall_ceiling.py $(A204_PAIR) --seed 13800000 --walls 0 36 40 60 64
	$(A171_PY) training/compare_wall.py $(A204_DIR)/match.json $(A204_PAIR) --wall 60 --seed 28000 --matches 160
