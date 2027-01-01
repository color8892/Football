# MotionBricks 離線補幀實驗

用本機足球動作庫重建跑步循環中央的 4 到 12 格。工具以 ONNX Runtime 在 CPU 執行 [NVIDIA MotionBricks SOMA](https://github.com/NVlabs/motionbricks/tree/54fc563aeaaf819a753d72cc9fdc6713989cdd43) FP32 權重，結果可交給既有的 Motion Matching 烘焙工具。原始動作、預設遊戲動作庫、物理模擬及 AI 訓練均維持原狀。

Windows 用 Git Bash 執行，虛擬環境的直譯器在 `.venv/Scripts/python.exe`。onnxruntime 1.32.0 沒有 Python 3.15 的套件，可用 `PYTHON` 指定 3.13，例如 Blender 內附的直譯器。Unreal 客戶端的側撲起身由 `client.py` 製作，見 [UE 5.9 移植計畫](../../docs/UE59-移植計畫.md)。

## 重現

從專案根目錄執行。首次安裝需 uv、Python 3.13、curl、sha256sum 與網路。模型大小約 758 MB，虛擬環境及模型都放在 `target/motionbricks/`。本機已有 `target/mocap/loops.json` 時可略過 Godot 匯出。

```sh
sh tools/motionbricks/setup.sh
mkdir -p target/mocap
XDG_DATA_HOME="$PWD/target/motionbricks/godot" godot --headless --path client/godot \
    --script "$PWD/tools/dump_loops.gd" -- "$PWD/target/mocap/loops.json"
target/motionbricks/.venv/bin/python -B tools/motionbricks/check.py
target/motionbricks/.venv/bin/python tools/motionbricks/inbetween.py --clip run --gap 8
python3 tools/bake_gait.py target/motionbricks/preview.json target/motionbricks/preview.bin
```

補幀本身可斷網執行。`bake_gait.py` 若沒有先前快取的 100STYLE 素材，會另向 Zenodo 下載。每次重新補幀都會覆寫預覽 JSON。其他片段、時間長度與平面位移都會保留。可用 `--clip "jog forward"` 切換跑法。只應輸入可循環的片段。

## 轉換與驗收

- 以片段長度換算來源取樣率。原始跑步循環有 43 格，含重複尾格，共 0.7 秒，即 60 Hz。模型在 30 Hz 取前後各 4 格作條件。網路最短輸出為 6 個 token，去掉多餘邊界後兩個錨點相距 17/30 秒。缺少的上下文用前後循環補齊。
- 來源只有 19 個關節的位置，依軀幹朝向與骨段方向估算 SOMA 的 30 個關節旋轉。手指、骨軸扭轉等無法從原始點完整還原。以預測旋轉做正向運動學，重採樣回來源時間，按待補區間長度混入網路的曲線細節，由 Hermite 插值維持兩端的位置和速度，再修正骨段長度與腳尖穿地。平面移動由遊戲控制。
- 本機以 `run` 第 17 至 24 格（從 0 開始）作為對照，19 關節平均位置誤差為 14.31 mm。套用相同骨長與腳尖修正的純 Hermite 基準為 15.77 mm。最大骨段長度差為 6.78 mm。這是單一循環的重建結果，尚未證明對其他動作或比賽觀感也有提升。
- `check.py` 另把這 8 格的關節位置全部清零，驗證輸出保持一致，同時檢查其他格、平面軌跡、足底、數值與骨段偏差。預覽庫在本機烘焙出 21,696 格。

[張量規格](https://github.com/NVlabs/motionbricks/blob/main/docs/onnx_inference.md) 與 [模型限制](https://github.com/NVlabs/motionbricks/blob/main/docs/soma_model.md#limitations) 見官方文件。散布前請查看 [各項授權](https://github.com/NVlabs/motionbricks#license)，包括模型適用的 NVIDIA Open Model Agreement。安裝腳本只取網路權重、關節清單與靜態骨架，不取 NVIDIA 範例動作。

## A67　跨動作過渡

`transitions.py` 使用前述 60 Hz 足球素材，建立慢跑加速、跑步減速、跑步轉左／右斜跑、左／右橫移轉前跑六組片段。從既有的 `loops.json` 和本機快取執行以下命令。烘焙前確認已有八份 100STYLE Neutral BVH，以免 `bake_gait.py` 首次抓取資料。

```sh
target/motionbricks/.venv/bin/python -B tools/motionbricks/transitions.py --check --require-model
python3 tools/bake_gait.py target/motionbricks/transitions.json target/motionbricks/transitions.bin
cp target/a56/glance.json target/motionbricks/glance.json
target/release/football-motion target/motionbricks/transitions.bin target/motionbricks/glance.json
XDG_DATA_HOME="$PWD/target/godot-data" godot --headless --path client/godot \
    --script "$PWD/tools/check_warp.gd" -- "$PWD/target/motionbricks/glance.json" --recorded
```

`--require-model` 會在缺少模型或套件時停止。省略此旗標可自動退回步態相位混合，或用 `python3 -B tools/motionbricks/transitions.py --check --fallback --output target/motionbricks/fallback.json` 明確測試只依賴 NumPy 的路徑。工具本身不連網。新片段名稱會註明 MotionBricks 或 Phase blend，輸出另存於 target，沒有改寫預設遊戲動作庫。散布模型、素材與衍生檔案前應個別確認權利，請一併參閱上方模型授權與 `tools/bake_gait.py` 的 100STYLE 來源標示。

- 每段有 147 個樣本。以第 42 至 76 格兩腿的姿勢差選出第二段的起始相位，混合兩條路徑的水平速度。前後各四個 30 Hz 樣本作為模型條件，模型與步態混合在中央各佔一半，在兩端模型權重及其一階導數均歸零。第 43 至 75 格套用骨長和足底限制，兩端保留錄製動作。烘焙時 `loop: false` 只採樣一次，留下最後一秒供 Motion Matching 預測。
- `--check` 檢查前後段完整性、有限值、足底高度、骨段誤差、逐格關節位移及模型是否確實改變過渡。六段在本機共增加 444 個 30 Hz 樣本。中央關節相對相位混合的平均位置差為 27.1 至 39.5 mm，這組數字僅反映兩種方法的差異。沒有對應的真實變向錄影作為誤差基準。配對器的選用比例含每段的錄製前後文。
