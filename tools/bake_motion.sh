#!/bin/sh
set -eu
mkdir -p target/mocap
echo 'config_version=5' >target/mocap/project.godot
unzip -oq 'Locomotion Pack.zip' jump.fbx running.fbx walking.fbx -d target/mocap
unzip -oq 'Soccer Game Pack.zip' 'header soccerball.fbx' 'offensive idle.fbx' 'jog forward.fbx' -d target/mocap
unzip -oq 'Soccer Game Pack.zip' -d target/mocap/pack
cp tools/bake_motion.gd target/mocap/
export XDG_DATA_HOME="$PWD/target/godot-data"
timeout 90s godot --headless --path target/mocap --script bake_motion.gd -- "$PWD/target/motion.bin"
mv target/motion.bin client/godot/motion.bin
