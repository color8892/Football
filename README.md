# FootBall

11 對 11 的足球模擬器，可以親自上場，也能看 AI 對踢。

- **模擬**：Rust 與 Rapier 3D，每秒 120 步。規則、球員 AI 和觸球都在這裡決定。
- **畫面**：Unreal Engine 5.9 負責即時對戰；Godot 4.8 也能對戰，還能看回放。
- **訓練**：Python 介面，用來訓練傳中、接應與盤帶模型。

## 試玩 UE 版（Windows）

需要 Rust、Unreal Engine 5.9，以及 Visual Studio 的 C++ 工具。在 PowerShell 執行，`$ue` 換成你的安裝位置：

```powershell
cargo build --release --locked -p football-cli
$ue = "$HOME\Epic Games\UE_5.9\Engine"
$project = "$PWD\client\unreal\FootBall.uproject"
& "$ue\Build\BatchFiles\Build.bat" FootBallEditor Win64 Development "-Project=$project" -WaitMutex
& "$ue\Binaries\Win64\UnrealEditor.exe" $project -game
```

首頁可以選即時對戰、左右路傳中練習，並開關四種球員 AI。人物與動作素材不在這個專案裡，沒有素材時會顯示簡化球員。準備方式見 [UE 5.9 移植計畫](docs/UE59-移植計畫.md)。

備妥素材後，`pwsh tools/package.ps1` 可打包成不需要 UE 和 Rust 的版本。打包版含第三方素材，確認授權前請勿散布。

## 試玩 Godot 版

需要 Rust 和 Godot 4.8：

```sh
make live        # 即時對戰
make live-cross  # 傳中練習
make play        # 首頁與回放，需要動作包
```

`Makefile` 是照 Linux 寫的。Windows 的做法見 [在 Windows 開發](docs/Windows-開發.md)。

## 操作

你控制藍隊。

| 按鍵 | 作用 |
| --- | --- |
| WASD、Shift | 移動、加速 |
| J、L、I、U | 短傳、傳中、長傳、直塞 |
| K | 射門或頭球，按住蓄力、放開出腳 |
| 空白鍵、Q | 起跳、切換球員 |
| Esc、R | 暫停、重新開始（Godot 版的 R 只在練習中有效） |
| Tab | 傳中練習換邊 |

其他按鍵和手把操作在暫停選單裡。

## 模擬一場 AI 比賽

```sh
target/release/football-cli --match 11 --seconds 300 --seed 7 --blue press --red wide --replay target/match.json
```

戰術有 `balanced`、`press`、`counter`、`wide`。相同的 `--seed` 會得到相同的比賽。回放用 Godot 版開啟。

## 專案結構

| 位置 | 內容 |
| --- | --- |
| `crates/` | 模擬核心、命令列程式、Python 介面、動作匹配 |
| `client/unreal`、`client/godot` | 兩個客戶端 |
| `training/` | AI 訓練與評估 |
| `tools/` | 素材匯入、打包與驗收 |
| `docs/` | 設計、數據與限制 |

測試：`cargo test --release --locked`。在 Windows 上目前有 5 項失敗，原因未查。

## 文件

- [各階段說明與完整指令](docs/完整索引.md)
- [UE 5.9 移植計畫](docs/UE59-移植計畫.md)
- [即時對戰](docs/A100-A107-即時對戰.md)、[傳中練習](docs/A108-A115-控球與傳中練習.md)
- [AI 訓練環境](docs/A24-AI訓練環境.md)、[模型聯賽](docs/A201-模型聯賽.md)
