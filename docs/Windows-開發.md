# 在 Windows 開發

打包檔含完整 Git 歷史、所有本機分支、訓練好的模型與遊戲素材。以下步驟還沒有在 Windows 上實測。

## 安裝

- Git for Windows
- Rust（rustup，選 MSVC），以及 Visual Studio Build Tools 的「使用 C++ 的桌面開發」
- Python 3.13 64 位元，安裝時勾選加入 PATH
- Godot 4.8 標準版

## 解壓縮

解到短的英文路徑，例如 `C:\dev`，得到 `C:\dev\FootBall`。不要放在 OneDrive 裡。

## 編譯與試玩

在 PowerShell 執行：

```powershell
cd C:\dev\FootBall
git status
cargo build --locked --release --workspace
Copy-Item target\release\football_sim.dll target\release\football_sim.pyd
```

用 Godot 匯入 `client\godot\project.godot`，按 F5 開首頁。模型已打包好，「AI 傳中」和「AI 盤帶」可以直接開。

要像 `make live-carry` 一樣直接開賽，把 `godot` 換成 Godot 執行檔的完整路徑：

```powershell
godot --path client\godot res://live_match.tscn -- --pair --dribble --aerial-ai --square-up
```

## 測試與訓練

Rust 測試可直接執行：

```powershell
cargo test --release --locked --workspace
```

Python 部分需要 `pip install numpy torch`，並設定環境變數。Windows 的路徑分隔是分號：

```powershell
$env:PYTHONPATH = "training;target\release"
$env:PYTHONUTF8 = "1"
$env:OMP_NUM_THREADS = "1"
python -B -m unittest discover -s training -p "test_carrier.py"
```

`Makefile` 和 `tools` 裡的檢查是照 Linux 寫的，直接在 Windows 執行會失敗。需要 `make accept-*`、`make measure-*` 或訓練時，用 WSL2 最省事：把同一個壓縮檔解到 WSL 的家目錄，照原本的指令執行。
