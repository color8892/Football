#!/bin/sh
# Bake the local character model for the match viewer. The model file is not
# part of the repository; without it the viewer shows its simple figures.
set -eu
mkdir -p target/model
echo 'config_version=5' >target/model/project.godot
cp tools/bake_player.gd target/model/
export XDG_DATA_HOME="$PWD/target/godot-data"
timeout 60s godot --headless --path target/model --script bake_player.gd -- "$PWD/Ch38_nonPBR.fbx" "$PWD/target/player.scn"
mv target/player.scn client/godot/player.scn
