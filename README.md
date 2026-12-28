# FootBall · A15.5 全场比赛真实性

Rust + Rapier 3D 在 120 Hz 下模拟传中和争顶，Godot 4.8 播放轨迹，Python 通过 PyO3 批量评估。A1–A6 每段 3 秒，A7–A10 每段 5 秒，A11 每段 8 秒。默认 CLI 保留单人传中，加 `--duel` 启用双人运动与受力。详见 [A2 无头验收](docs/A2-无头验收.md) 和 [A1 单人验收](docs/A1-无头验收.md)。

## A32 歐冠規則

手球、間接任意球、8 秒規則、傷病、延長賽、兩回合和黃牌停賽。`python3 tools/champions.py` 跑完整個賽季。詳見 [A32 歐冠規則](docs/A32-歐冠規則.md)。

## A31 門將

門將會出擊、解圍、拳擊和用腳控球，也能由 AI 操作。詳見 [A31 門將](docs/A31-門將.md)。

## A30 比賽規則

加入黃牌、紅牌、換人、補時和回傳門將的規則。平手由點球大戰決勝，每場都有勝負。詳見 [A30 比賽規則](docs/A30-比賽規則.md)。

## A29 點球助跑

主罰先助跑再踢，門將能從跑動方向判斷。詳見 [A29 點球助跑](docs/A29-點球助跑.md)。

## A28 點球訓練

主罰和門將互相對練，學會混合各種踢法和撲法。執行 `make penalties`，詳見 [A28 點球訓練](docs/A28-點球訓練.md)。

## A27 急停變向

快帶時煞停、把球拉向另一側，甩開迎面過來的對手。詳見 [A27 急停變向](docs/A27-急停變向.md)。

## A26 高速盤帶

前方有空間時，持球人把球往前推並全速跟上。詳見 [A26 高速盤帶](docs/A26-高速盤帶.md)。

## A25 動作匹配

走、跑、起步、急停和轉身改用真人動作，觸球仍由物理決定。先執行一次 `make gait`，再執行 `make view-11`。使用 [100STYLE](https://zenodo.org/records/8127870) 資料集（Ian Mason，CC BY 4.0）。詳見 [A25 動作匹配](docs/A25-動作匹配.md)。

## A24 AI 訓練環境

一個模型操作全隊 11 名球員，可模仿規則 AI，再用強化學習改進。執行 `make train`。詳見 [A24 AI 訓練環境](docs/A24-AI訓練環境.md)。

## A23 跑步步態

步幅隨速度變大，著地的腳不再滑動。詳見 [A23 跑步步態](docs/A23-跑步步態.md)。

## A22 定位球

有分工的角球、人牆與直接任意球、點球，以及有利進攻規則。觀看比賽時按 P 跳到下一個定位球。詳見 [A22 角球、任意球與點球](docs/A22-定位球.md)。

## A21 反击、护球、过人与动作

反击、身体护球和停球、假动作、球员差异，以及动作包全部 54 段动作和本地人物模型。观看比赛时按 N 逐段查看动作。详见 [A21 反击、护球、过人与动作](docs/A21-护球过人与动作.md)。

## A20 冲刺

趟球后全速追赶的盘带冲刺，以及按时机和体力触发的无球冲刺。详见 [A20 盘带冲刺与无球冲刺](docs/A20-冲刺.md)。

## A19 内切与二过一

边路持球人内切射门，以及传球后前插的二过一。详见 [A19 内切与二过一](docs/A19-内切与二过一.md)。

## A18 防守应对

套边换防、禁区盯人和 counter 的紧凑防线。详见 [A18 防守应对](docs/A18-防守应对.md)。

## A17 边路进攻

套边、下底、倒三角和禁区包抄。详见 [A17 边路进攻](docs/A17-边路进攻.md)。

## A16 压迫与破解压迫

接应、直塞、带球突进、禁区前沿远射、压迫耗能和启动时机。详见 [A16 比赛机制](docs/A16-比赛机制.md)。

## A15.5 节奏、体能与精细接触

运行 `make accept-a15.5` 进行 8 场短赛、骨骼回放与两场 90 分钟无头对照。查看 [A15.5 验收和统计口径](docs/A15.5-无头验收.md)。`make view-7` 与 `make view-11` 播放新版本回放，持球时显示球员剩余体能。历史 A12–A15 报告中的接触模型与测试结果仅对应旧版本。

`make balance` 用随机种子批量对照 11 对 11 的四种战术，检查进球、射门、传球成功率、各项机制是否出现，以及比赛有没有冻结。胜负只作参考。目前部分组合仍超出范围，该目标会失败。`--seed` 让每次出脚带有可重复的小误差，默认 0 为无扰动。

```sh
make balance
target/release/football-cli --match 11 --seconds 5400 --blue press --red wide --seed 7
```

## A12–A15 全场比赛

运行 `make view-7` 或 `make view-11` 查看比赛，按 C 切换全场视角。运行 `make accept-a15` 联合验收四个阶段。详见 [场景、参数、验收和已知限制](docs/A12-A15-无头验收.md)。

```sh
make build
target/release/football-cli --match 7 --blue-shape 321 --seconds 120
target/release/football-cli --match 11 --blue counter --red wide --red-shape 442 --seconds 120
```

## A11 多人跑位与攻防转换

`make view-a11` 从传中、争顶、门将脱手和补射开始。按 N 切换到防守反击、进攻回收、远点争顶，B 返回。对比 `break` 与 `recycle` 可以看到中场站位如何改变同一次解围后的球权。详见 [A11 场景和无头验收](docs/A11-无头验收.md)。

```sh
make accept-a11
target/release/football-cli --play break
target/release/football-cli --play recycle --right --replay target/recycle-right.json
```

## A7–A10 连续攻防

运行 `make view-a10` 看传中争顶。按 N 依次切到门将脱手后补射、抽射扑出后补射，B 返回。运行 `make accept-a10` 无头验收。详见 [场景、参数与验收记录](docs/A7-A10-无头验收.md)。

```sh
make build
target/release/football-cli --play sequence
target/release/football-cli --play sequence --grip 0 --replay target/loose.json
target/release/football-cli --play sequence --reaction-ms 700
```

## A6 射门专项

`make view-a6` 打开射门回放，F 切换六种脚法、受压抽射和击柱回弹，C 切换近景，空格暂停，左右键逐帧。`make accept-a6` 进行无头验收。详见 [A6 参数与验收报告](docs/A6-无头验收.md)。

```sh
make build
target/release/football-cli --shot power --pressure 1
target/release/football-cli --shot curl --right --replay target/curl.json
target/release/football-cli --shot volley
target/release/football-cli --shot halfvolley --timing-ms -100
```

## A5 传球专项

运行 `make view-a5` 观看传中，P 轮换八种传球，C 切换脚部近景，空格暂停，左右键逐帧。黄色标记显示球经过测量线的位置。用 `make accept-a5` 执行无头验收。详见 [A5 参数与验收报告](docs/A5-无头验收.md)。

```sh
make build
target/release/football-cli --pass short
target/release/football-cli --pass long --distance 30
target/release/football-cli --pass cross --receive-speed 7 --cushion 1
target/release/football-cli --pass inswing --right --replay target/inswing.json
```

## A4 地面控球

运行 `make view-a4` 进入近景，用 G 轮换盘带、加速趟球、变向、停球和护球。运行 `make accept-a4` 做无头验收。参数、物理假设和测试结果见 [A4 无头验收](docs/A4-无头验收.md)。

```sh
make build
target/release/football-cli --ground dribble --pace 2.6
target/release/football-cli --ground sprint --pace 6.3
target/release/football-cli --ground turn --turn-deg 55 --right --replay target/turn.json
target/release/football-cli --ground trap --receive-speed 7 --cushion 1
target/release/football-cli --ground shield --brace 0
```

## A3 动作回放

在根目录运行 `make view-a3` 进入双人争顶近景。C 切换全场与近景，D 轮换卡位、拦截、相向冲顶和连续折射等场景，空格暂停，左右键逐帧，S 切换速度，R 重播。进攻方穿橙衣，防守方穿蓝衣。

- `make motion` 用 unzip 和 Godot 4.8 从本地两个原始 ZIP 提取全部所需 FBX，并烘焙到 client/godot/motion.bin。运行客户端前需生成一次。请保留原压缩包名称，Make 会在素材或烘焙工具变化时重新生成。
- `make accept-a3` 无头检查 20 份回放的实际骨骼与模型位置。结果见 [A3 验收](docs/A3-无头验收.md)。该目标不需要 GPU、Python 深度学习库或云端实例。
- `make build` 和 Python 训练仍独立运行，无需动画资源。Rust 输出的碰撞点、运动轨迹和争顶结果驱动模型，模型不会反向改变得分。

## 双人卡位与争顶

```sh
make build
target/release/football-cli --duel shield
target/release/football-cli --duel shield --attacker-brace 0
target/release/football-cli --duel intercept --defender-mass 92 --attacker-height 1.90
target/release/football-cli --duel race --jump-ms 600 --defender-jump-ms 750
target/release/football-cli --duel aerial --preset lofted --right --replay "$PWD/target/duel.json"
```

- `shield` 中锋先占位，后卫从侧后方压迫。`intercept` 后卫先占位，双方交换动作和起跑方向。
- `race` 两人从左右切入。`aerial` 两人从球门前后相向冲入，标准设置下在空中相撞。改变起跳时间可能让双方在地面先接触。
- `--attacker-mass`、`--defender-mass` 各 50 至 115 kg。`--attacker-height`、`--defender-height` 各 1.55 至 2.10 m。默认 78 kg、1.80 m。
- `--attacker-brace`、`--defender-brace` 从 0 到 1，影响低速时的地面支撑与平衡。起跳后不能靠站稳参数改变空中惯性。
- 进攻方沿用下方的 `--jump-ms`、`--jump-speed`、`--run`、`--power`、`--offset`、`--yaw`、`--press`。防守方可独立指定 `--defender-jump-ms`、`--defender-jump-speed`、`--defender-run`、`--defender-power`。双方默认使用所选传中的预设起跳时间。双人场景不能搭配 `--no-header`。
- 结果中 `duel.first_header` 是第一个头球触球者。按时间排列的 `duel.touches` 区分头球和身体折射，允许同一步内多次触球。每个触球事件里的 `impact.head_velocity` 沿用旧字段名，身体折射时表示对应碰撞部位的球心速度。`contact_ticks` 是身体接触步数，`aerial_ticks` 只计双方都离地的接触步数。`jumps` 和回放每帧的 `players` 均按进攻方、防守方排列。
- `make view-a2` 从中锋卡位开始。D 轮换四个场景及一次快速传中连续折射，橙衣代表进攻方，蓝衣代表防守方。也可运行 `godot --path client/godot -- "$PWD/target/duel.json"` 读取上面生成的自定义回放。

## 本地使用

已在 Debian 13、Rust 1.100、Godot 4.8、Python 3.13、PyTorch 2.6 下验证。首次构建需准备 Cargo 依赖。

| 命令 | 用途 |
| --- | --- |
| `make build` | 构建原生 CLI，无需 Godot 或 Python |
| `cargo test --locked` | 仅运行 Rust 测试 |
| `make demo` | 生成 8 份单人 JSON 回放，不打开窗口 |
| `make check` | Rust 测试和 Godot 无头回放检查 |
| `make python-check` | Linux 下核对 PyO3、PyTorch 和 CLI 的结果 |
| `make accept-a1` | 完整 A1 无头验收，结果表写入 `target/a1-matrix.csv` |
| `make duels` | 生成 5 份双人回放，不打开窗口 |
| `make accept-a2` | 无头运行 A1 回归和 A2 验收，结果表写入 `target/a2-matrix.csv` |
| `make view` | 打开 Godot 查看轨迹，需图形环境 |

回放中按 1 / 2 / 3 比较提前、标准和延迟起跳。按 4 至 8 切换快速、高吊、低平、内旋和外旋。空格暂停，左右键逐帧，R 回到起点，S 切换速度，Esc 退出。浅蓝点是来球轨迹，绿色点是触球后轨迹，橙色刻度是首次头球触球时刻。

## 传中与头球

从项目根目录运行。命令行显式参数覆盖预设。预设仅提供初速度、旋转与起跳时间，球出脚后不会自动追踪接球人。

```sh
make build
target/release/football-cli --preset driven
target/release/football-cli --preset lofted --no-header
target/release/football-cli --preset inswing --right --run 3 --offset 1
target/release/football-cli --jump-ms 650 --press 20 --yaw 15 --power 1 --replay "$PWD/target/custom.json"
godot --headless --disable-render-loop --path client/godot -- --check "$PWD/target/custom.json"
```

| 参数 | 范围和方向 |
| --- | --- |
| `--preset` | standard、driven、lofted、low、inswing、outswing |
| `--speed` / `--lift` | 水平速度 8 至 35 m/s，竖直初速度 0 至 15 m/s |
| `--angle` | 水平方向相对横传的角度，±30°，正值朝球门 |
| `--spin` / `--backspin` | 各 ±60 rad/s，正侧旋弯向球门，正回旋增加升力，负回旋产生下坠 |
| `--right` | 从另一侧起球，镜像水平运动和自旋方向 |
| `--no-header` | 移除接球人的碰撞和显示，可单独观察球路 |
| `--jump-ms` / `--jump-speed` | 起脚后 0 至 1500 ms 起跳，竖直速度 2 至 4 m/s |
| `--run` / `--offset` | 冲向球门的速度 0 至 6 m/s，起跳位置偏移 ±3 m，正值离球门更远 |
| `--power` | 甩头速度控制 0 至 1，0 保留基础动作 |
| `--yaw` / `--press` | 侧向甩头 ±45°，下压 ±30°，正下压提高接触部位。两者改变头部运动，出球方向由碰撞决定 |

标准输出为一行 JSON。`--replay` 会覆盖指定文件。查看自定义回放可用 `godot --path client/godot -- "$PWD/target/custom.json"`。

- 坐标单位为米，Y 向上，球门方向为 −Z。每秒 120 步，含初态共 361 帧。v1 回放保留原字段，新增每帧角速度 `omega` 和身体地面投影的纵坐标 `base_z`。
- `header_tick` 是首次头球所在步。`impact` 记录步内时间、接触点、法线、头速、球速变化和冲量。球心和头部中心的最近距离是 `closest_m`，关闭头球时保留虚拟接球人作为距离参考。
- `cross_peak_m` 为首次触地或头球前的采样球心最高点。`first_bounce` 给出首次触地所在步、该步结束位置和步前后的竖直速度。`goal_tick` 与 `goal_position` 记录整球过线的步数及插值球心位置，未发生的事件为 null。

## Python 批量评估

执行 `make python-check` 后，在 Linux 上可运行以下例子。

```sh
PYTHONPATH=target/release python3 - <<'PY'
import football_sim
print(football_sim.duels([{"attacker_brace": 1}, {"attacker_brace": 0}],
                         scene="shield", preset="standard", right=False))
print(football_sim.drills([{"jump_ms": 650}, {"press": 20}, {"run": 3, "offset": 1}],
                          preset="standard", right=False, no_header=False))
PY
```

动作字典使用 CLI 的数字参数名，连字符改为下划线。逐项返回 `((header_tick, goal_tick, closest_m), outgoing, first_bounce_position)`。保留 A0 的 `crosses([(jump_ms, lift, spin)])` 接口。这些接口是单次动作评估。连续控制和训练见 A24，尚未接入 Colab 或 ONNX 推理。上述命令都不会启动云端实例。


`duels` 每项返回 `(first_header, (header_tick, goal_tick, closest_m), peaks, takeoff_balances, contact_ticks, aerial_ticks)`。峰值和起跳平衡数组都按攻、防排列。Python 的双人参数与 CLI 一致，字典键使用下划线。单人模式的 `--offset` 是起跳时的目标偏移，双人模式为进攻方的起点和目标点偏移，真实起跳位置还会受到惯性与对手挤压影响。

## 开发参考

[战术与录像参考](docs/战术与录像参考.md) 收录本地视频时间码、传中与后插上场景，以及战术 AI 的对照测试建议。
