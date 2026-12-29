# FootBall

11 對 11 的足球模擬器。物理用 Rust 和 Rapier 3D 以每秒 120 步計算，Godot 4.8 支援即時操作和回放，Python 介面用來訓練 AI。

## 開始使用

用 Rust 和 Godot 4.8 直接上場。即時模式不需要動作包，沒有本機人物模型時會使用簡化球員。

```sh
make live
```

你控制藍隊，預設踢 120 秒的 11 對 11。WASD 移動，Shift 加速，J 傳球，L 傳中，空白鍵起跳，K 射門或頭球。按住球路鍵蓄力，放開出球。Esc 可暫停並查看鍵盤和手把操作。詳見 [A100～A107 即時對戰和無頭驗收](docs/A100-A107-即時對戰.md)。

### 傳中練習

執行 `make live-cross`，或從首頁進入「傳中練習」。右路向上進攻時，左上輕按 L 找近柱，向左蓄力找遠柱，左下倒三角。空白鍵起跳，K 頭球攻門。按 R 或按下左搖桿重試，Tab 左右互換。詳見 [A108～A115 控球、動作匹配與傳中練習](docs/A108-A115-控球與傳中練習.md)。

### A194 近柱、遠柱與站位

`--aerial-ai 317` 讓接應者站到球路旁擦頂，而不是正面把球頂回去。200 組完整比賽中，每場頭球進球由 0.655 升到 1.055。`829` 再加上目標選擇，進球更多，但總進球超出平衡範圍。建議值已由 61 改為 317，不帶數值的 `--aerial-ai` 即為此值。詳見 [分岔試驗與比賽對照](docs/A194-近柱遠柱與站位.md)。

### A193 甩頭與力量

搖桿置中按 K 時球員會自己搶點頂球。頭球紀錄加入球旋、額頭速度與觸球早晚，稽核確認觸球不會憑空增加能量。軀幹預轉（`aerial_ai` 位元 128）在練習有效、比賽未證實，預設關閉。詳見 [稽核與對照](docs/A193-甩頭與力量.md)。

### A192 頭球自由瞄準

放開 K 時按住 Z／C 瞄左右、V／X 瞄高低，手把用右搖桿。搖桿置中時球員會自己搶點。Python 設定 `aim=True`。詳見 [規格與量測](docs/A192-頭球自由瞄準.md)。

### A188～A191 防守預判與爭頂

`make accept-a191` 驗證雙方對傳中的預判、卡位與起跳，CLI 以 `--aerial-ai` 開啟，Python 設定 `aerial_ai=61`。面對同樣的新守方，第 3 級頭球率由 6.52% 升到 10.14%，第 4 級無可證實的改善，完整比賽的頭球進球與 A155 無顯著差異，因此仍預設關閉。`assist=True` 讓外部指令微調內建球員，全零指令等於內建比賽。詳見 [失敗診斷、消融與整場對照](docs/A188-A191-防守預判與爭頂.md)。

### A172～A187 傳中接應與二點球

`make accept-a187` 在本機驗證物理環境和訓練工具。這輪用 209 萬個環境步訓練接應選擇，另做二點球 PPO 對照。新模型在四級保留測試的頭球進球率為 15.76%，內建 AI 為 25.51%。遊戲維持內建 AI。詳見 [採樣、Colab 訓練與對照報告](docs/A172-A187-傳中接應與二點球.md)。

### A156～A171 無頭訓練與 Colab

執行 `make bench-a171` 在本機量測模擬、推論與更新速度。`make accept-a171` 驗證訓練流程，兩者都不會啟動 Colab。首輪 T4 已完成 118,784 個環境步，四組權重都留在本機。頭球成績仍落後內建 AI，遊戲預設維持原策略。詳見 [測速、訓練設定與保留測試](docs/A156-A171-Colab訓練與吞吐量.md)。

### A140～A155 高壓防守、傳控與爭頂

執行 `make live-composure` 玩 11 對 11，或用 `make live-cross COMPOSURE=1` 練習傳中。AI 會提早煞車、封住反擊路線，受壓時也能選擇頭球回做。門將接高球時會考慮肩部緩衝，撲出近射後需要時間恢復。詳見 [A140～A155 無頭驗收](docs/A140-A155-高壓防守與傳控.md)。

CLI 和訓練腳本使用 `--composure`，Python 環境設定 `composure=True`。預設比賽與舊版旗標保留原行為。

### A132～A139 比賽真實性與獨立驗收

執行 `make live-realism` 玩 11 對 11，或用 `make live-cross REALISM=1` 練習傳中和爭頂。新版調整了 AI 射門、門將撲救和接高球、封堵、身體對抗判罰、腳下連續碰撞與傳控節奏。CLI 和訓練腳本使用 `--realism-pass`，Python 環境設定 `realism_pass=True`。

100 組完整配對中，傳球成功率及傳中後攻方頭球第一觸比例達標，進球、傳球次數與點球仍偏高。詳見 [A132～A139 驗收報告](docs/A132-A139-比賽真實性與獨立驗收.md)。

### A124～A131 比賽節奏與傳中搶點

執行 `make live-tuned` 試玩調校後的 11 對 11，或執行 `make live-cross TUNED=1` 練習傳中。新版 AI 依實際出腳和球路選擇接應時機。門將會評估出擊路線，禁區內的防守者會分工搶二點球、守中和盯人。原有指令維持原設定。

CLI 與訓練指令加上 `--match-tuning`，Python 建立環境時設定 `match_tuning=True`。詳見 [A124～A131 全場對照與無頭驗收](docs/A124-A131-比賽節奏與傳中搶點.md)。

### A116～A123 觸球與二點球

傳中練習預設使用新版物理。球出腳後，畫面會列出最近三次關鍵觸球、觸球前後球速，以及雙方開始追二點球的時間。試著用相同蓄力傳遠柱，第二次稍晚起跳，觀察頭球方向和防守球員的解圍。

執行 `make live-contact` 可在 11 對 11 試用新版。一般對戰 `make live` 保留 A115 設定，因為新版全場 AI 測試出現進球增加、傳中後攻方先頂到球的次數下降。詳見 [A116～A123 物理與無頭驗收](docs/A116-A123-觸球與二點球.md)。

### 比賽庫與回放

準備 Python 3，將本機素材 `Locomotion Pack.zip`、`Soccer Game Pack.zip` 放在根目錄。人物模型 `Ch38_nonPBR.fbx` 可省略。

```sh
make play
```

首頁列出電腦上的比賽。按「即時對戰」控制藍隊，或按「＋ AI 比賽」選擇戰術並生成回放。有訓練好的 `target/trial2.pt` 時，藍隊可以選 AI。

也可以用指令產生比賽：

```sh
target/release/football-cli --match 11 --seconds 300 --seed 7 --blue press --red wide --replay target/match.json
godot --path client/godot res://match_pitch.tscn -- "$PWD/target/match.json"
```

戰術有 `balanced`、`press`、`counter`、`wide`，陣型用 `--blue-shape 433` 或 `442`。相同的 `--seed` 會得到相同的比賽，預設 0 不加隨機誤差。回放最長 300 秒；要看更長比賽的片段，加上 `--from 秒數`。

播放器的操作和一般影片網站相同：點畫面暫停、拖曳時間軸、按兩下全螢幕。時間軸上的圓點是進球。

| 按鍵 | 作用 |
| --- | --- |
| 空白鍵、K | 播放或暫停 |
| ← / →，J / L | 倒退或快轉 5 秒，10 秒 |
| , / . | 逐格 |
| Ctrl + ← / → | 上一個或下一個精彩片段 |
| 0 – 9 | 跳到 0% – 90% |
| < / > | 放慢或加快 |
| F、C、M | 全螢幕、全場視角、小地圖 |
| P、U、N / B | 下一個定位球、下一次換人、逐一看動作 |
| ? | 顯示全部快捷鍵 |
| Esc | 回首頁 |

## 常用指令

| 指令 | 作用 |
| --- | --- |
| `cargo test --release` | 全部 Rust 測試 |
| `make train` | 訓練操作全隊的 AI，建議用 GPU |
| `make penalties` | 訓練點球的主罰和門將 |
| `python3 tools/champions.py` | 踢完一整個歐冠賽季 |
| `make gait` | 準備真人跑步動作，只需一次 |
| `make accept-a15.5` | 比賽驗收 |
| `make accept-a131-core` | Rust 專項、Python 訓練一致性、手動傳中和短場比較 |
| `make accept-a131` | 加上 Godot 即時對戰、傳中練習與骨架驗收 |
| `make accept-a131-full` | A123 對 A131，30 組同種子、同戰術的 90 分鐘比賽 |
| `make accept-a155-core` | Rust 專項、Python 訓練環境、傳中和短場對照 |
| `make accept-a155` | 加上 Godot 無頭對戰、傳中練習與動作匹配 |
| `make accept-a155-full` | A139 對 A155，100 組完整配對。可加 `STRICT=1` 檢查調校目標與新版棄賽 |
| `make accept-a139-core` | Rust 專項、Python 一致性、手動爭頂和短場對照 |
| `make accept-a139` | 加上 Godot 無頭對戰、傳中練習及動作匹配 |
| `make accept-a139-full` | A131 對 A139，30 組開發賽和 70 組保留賽。可加 `STRICT=1` 強制檢查目標範圍 |
| `make accept-a115-core` | 無頭驗收盤帶、傳中和雙人空中碰撞，不需 Godot |
| `make accept-a115` | 包含核心驗收及 Godot 控制、相機、動作匹配和傳中練習 |
| `make accept-a107` | 無頭驗證真人指令、傳中接頭球、AI 環境、Godot 互動和存檔 |
| `make accept-a107-full` | 30 組 90 分鐘 AI 比賽對照，共 60 場 |
| `make view-a99` | 爭頂改向後接球，可用 A99=duel、flick、spill、crowd 切換場景 |
| `make accept-a99-core` | 純無頭快速驗收，無需 Godot 或動作素材 |
| `make accept-a99` | 加入 Godot 骨架、著地、選幀及接觸對齊檢查 |
| `make accept-a99-full` | 30 場 90 分鐘賽事與 200 組練習，預設四個並行賽事 |
| `make view-a91` | 完整物理傳中破門，A91=save 看魚躍撲救，A91=crowd 看多人爭頂 |
| `make accept-a91` | 無頭驗收 16 關節、腳底摩擦、五種傳中、頭球、門將和 AI 並行 |
| `make view-a75` | 主動式身體物理特寫，A75=cross 看傳中頭球，A75=fall 看碰撞起身 |
| `make accept-a75` | 無頭檢查身體碰撞、甩頭、跌倒、AI 並行和 Godot 觸球 |
| `make view-a68` | 半速觀看起步、衝刺、急停、轉身、側移和傳球，顯示身高、體重及速度 |
| `make accept-a68` | 無頭檢查選幀、變速過渡、支撐腳、轉髖、個人跑姿與觸球 |
| `make accept-a67`、`make view-a67` | 使用本機 MotionBricks 模型烘焙六種過渡，另存同場回放 |
| `make view-a60` | 戰術特寫顯示近柱、遠柱、後排及二點球，A60=dive 切換魚躍 |
| `make view-a59` | 看失衡撐地，A59=188 可看側滾起身 |
| `make view-a58` | 頭頸追球、甩頭和跟隨 |
| `make view-a57` | 門將摘球，A57=punch 可看單拳擊球 |
| `make accept-a60` | 無頭驗收 A56～A60 的分區跑位、接觸、骨架和回放 |
| `make view-a56` | 傳中特寫，可用 A56=duel、glance、catch、punch、dive 切換 |
| `make accept-a56` | 無頭比對傳中、空中受力、頭球、門將和五段回放 |
| `make view-a52` | 半速觀看疲勞傳球與三次失衡脫球，顯示平衡與動作品質 |
| `make accept-a52` | 無頭驗收雙方平衡、掉球後的球權、受干擾頭球與疲勞 |
| `make view-a48` | 看犯規後倒地、撐地和起身 |
| `make view-steps` | 查看肩撞後的失衡補步 |
| `make view-air-pair` | 看傳中爭頂時的收肩和屈肘 |
| `make accept-a48` | 無頭驗收全身受力、補步、撐地和空中避讓 |
| `make view-a44` | 半速觀看雙人碰撞、失衡與回正 |
| `make view-landing` | 觀看四次傳中爭頂的落地反應 |
| `make accept-a44` | 無頭驗收身體反應、雙人手臂、視線、步態與特寫 |
| `make view-shield` | 從 11 對 11 回放觀看近身護球與肩膀卡位 |
| `make view-a35` | 半速特寫觀看低傳魚躍頭球、撐地及起身 |
| `make accept-a35` | 無頭驗收身體對抗和魚躍碰撞 |
| `make view-a34` | 半速特寫觀看傳中爭頂，N / B 切換 |
| `make accept-a34` | 無頭驗收跑動、起跳、頭球接觸和落地 |
| `make view-motionbricks` | 可選的 NVIDIA MotionBricks 離線補幀預覽，首次下載模型約 758 MB |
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

- [A92～A99 身體支撐、多人爭頂與無頭驗收](docs/A92-A99-爭頂與比賽驗收.md) 使用 `--realistic-physics`，包含 A91 全身物理
- [A76～A91 全身物理、傳中與頭球](docs/A76-A91-全身物理與頭球.md) 使用 `--full-physics`，包含 A75 主動身體控制
- [A69～A75 主動式身體物理](docs/A69-A75-主動式身體物理.md) 可用 `--active-body` 開啟，支援 CLI 與 Python 訓練
- [A61～A68 跑姿與步幅](docs/A61-A68-跑姿與步幅.md) 包含步態對照、接球預備動作和 MotionBricks 選配庫
- [A57～A60 落地與傳中跑位](docs/A57-A60-落地與傳中跑位.md) 包含門將、追球、撐地、翻滾及二點球戰術圖示
- [A53～A56 傳中、爭頂與門將出擊](docs/A53-A56-傳中爭頂與門將出擊.md) 包含五組實戰回放與驗收資料
- [A49～A52 比賽平衡、脫球與爭頂](docs/A49-A52-比賽平衡與爭頂.md) 包含 Rust 判定、CLI、AI 環境與 Godot 回放
- [A45～A48 倒地、補步與空中接觸](docs/A45-A48-倒地補步與空中接觸.md) 涵蓋全身物理、手掌支撐和雙人爭頂
- [A41～A44 身體對抗與個人跑姿](docs/A41-A44-身體對抗與個人跑姿.md) 包含上半身受力、雙人卡位、轉頭觀察和落地回穩
- [A37～A40 動作匹配與全身 IK](docs/A37-A40-動作匹配與全身IK.md) 使用 `make view-a40` 查看衝刺、急轉、減速和出腳特寫
- [A36 動態傳中接應](docs/A36-動態傳中接應.md) 包含 11 對 11 的站立頭球、跳躍爭頂、魚躍和胸停
- [A35 身體對抗與魚躍頭球](docs/A35-身體對抗與魚躍頭球.md) 包含護球、空中失衡、恢復與低傳魚躍練習
- [A34 跑動與爭頂](docs/A34-跑動與爭頂.md) 涵蓋 Motion Matching、觸球插值與 MotionBricks 離線補幀
- [A33 影片參考與動捕](docs/A33-影片參考與動捕.md)：8 部影片的畫風、缺少的動作和動捕計畫
- [A25 動作匹配](docs/A25-動作匹配.md)：使用 [100STYLE](https://zenodo.org/records/8127870) 資料集（Ian Mason，CC BY 4.0）
- [A23 跑步步態](docs/A23-跑步步態.md)

**早期內容**

- [單項場景手冊](docs/單項場景手冊.md)：傳中、爭頂、控球、射門等單項場景的指令和參數
- [早期驗收](docs/早期驗收/)：A1 至 A15.5 的驗收報告
- [戰術與錄像參考](docs/战术与录像参考.md)
