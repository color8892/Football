# FootBall

11 對 11 的足球模擬器。物理用 Rust 和 Rapier 3D 以每秒 120 步計算，Godot 4.8 播放比賽，Python 介面用來訓練 AI。

## 開始使用

需要 Rust、Godot 4.8 和 Python 3。動作和人物素材不在版本庫裡，請先把 `Locomotion Pack.zip`、`Soccer Game Pack.zip` 放在根目錄。人物模型 `Ch38_nonPBR.fbx` 可省略，沒有時會顯示簡化人物。

```sh
make view-11
```

這會建置程式、產生一場比賽並打開畫面。自訂比賽：

```sh
target/release/football-cli --match 11 --seconds 300 --seed 7 --blue press --red wide --replay target/match.json
godot --path client/godot res://match_pitch.tscn -- "$PWD/target/match.json"
```

戰術有 `balanced`、`press`、`counter`、`wide`，陣型用 `--blue-shape 433` 或 `442`。相同的 `--seed` 會得到相同的比賽，預設 0 不加隨機誤差。回放最長 300 秒；要看更長比賽的片段，加上 `--from 秒數`。

播放時的按鍵：

| 按鍵 | 作用 |
| --- | --- |
| 空格、← / → | 暫停、逐格 |
| R、S | 重播、切換速度 |
| C | 全場視角 |
| P | 下一個定位球 |
| U | 下一次離場或上場 |
| N / B | 逐一看動作 |
| H | 顯示或隱藏按鍵說明 |

## 常用指令

| 指令 | 作用 |
| --- | --- |
| `cargo test --release` | 全部 Rust 測試 |
| `make train` | 訓練操作全隊的 AI，建議用 GPU |
| `make penalties` | 訓練點球的主罰和門將 |
| `python3 tools/champions.py` | 踢完一整個歐冠賽季 |
| `make gait` | 準備真人跑步動作，只需一次 |
| `make accept-a15.5` | 比賽驗收 |
| `make accept-motion` | 檢查動作片段都用得到 |
| `make balance` | 四種戰術批次對戰，觀察平衡。目前有幾項超出範圍，會回報失敗 |

## 文件

**規則與門將**

- [A32 歐冠規則](docs/A32-歐冠規則.md)：手球、傷病、延長賽、兩回合、停賽與整個賽季
- [A31 門將](docs/A31-門將.md)：出擊、解圍、腳下控球
- [A30 比賽規則](docs/A30-比賽規則.md)：牌、換人、補時、回傳、點球大戰
- [A22 定位球](docs/A22-定位球.md)：角球、任意球、點球

**AI 訓練**

- [A24 AI 訓練環境](docs/A24-AI訓練環境.md)：一個模型操作全隊
- [A28 點球訓練](docs/A28-點球訓練.md)

**球員能力**

- [A29 點球助跑](docs/A29-點球助跑.md)
- [A27 急停變向](docs/A27-急停變向.md)
- [A26 高速盤帶](docs/A26-高速盤帶.md)
- [A21 反擊、護球、過人](docs/A21-护球过人与动作.md)
- [A20 衝刺](docs/A20-冲刺.md)

**團隊戰術**

- [A19 內切與二過一](docs/A19-内切与二过一.md)
- [A18 防守應對](docs/A18-防守应对.md)
- [A17 邊路進攻](docs/A17-边路进攻.md)
- [A16 壓迫與破解壓迫](docs/A16-比赛机制.md)

**動畫**

- [A33 影片參考與動捕](docs/A33-影片參考與動捕.md)：8 部影片的畫風、缺少的動作和動捕計畫
- [A25 動作匹配](docs/A25-動作匹配.md)：使用 [100STYLE](https://zenodo.org/records/8127870) 資料集（Ian Mason，CC BY 4.0）
- [A23 跑步步態](docs/A23-跑步步態.md)

**早期內容**

- [單項場景手冊](docs/單項場景手冊.md)：傳中、爭頂、控球、射門等單項場景的指令和參數
- [早期驗收](docs/早期驗收/)：A1 至 A15.5 的驗收報告
- [戰術與錄像參考](docs/战术与录像参考.md)
