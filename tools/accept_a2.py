"""Run deterministic two-player drills with no renderer, test replay-space invariants."""
import csv
import json
import math
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / 'target/release/football-cli'
OUT = ROOT / 'target/a2-matrix.csv'
SCENES = ('shield', 'intercept', 'race', 'aerial')
DELIVERIES = ('standard', 'driven', 'lofted', 'inswing', 'outswing', 'low')


def run(args, path=None):
    cmd = [CLI, *map(str, args)]
    if path:
        cmd.extend(['--replay', path])
    result = json.loads(subprocess.check_output(cmd))
    if path:
        data = json.loads(path.read_bytes())
        assert result == data['outcome'], args
        check_frames(data, args)
    return result


def check_frames(data, args):
    stats = data['outcome']['duel']
    frames = data['frames']
    assert len(frames) == 361 and data['hz'] == 120
    spacing = math.inf
    peak = [0., 0.]
    for tick, frame in enumerate(frames):
        a, b = frame['players']
        assert frame['head'] == a['head']
        assert frame['ball'][1] > 0.075 and math.hypot(*frame['velocity']) < 50, (args, tick)
        dist = math.hypot(a['feet'][0] - b['feet'][0], a['feet'][2] - b['feet'][2])
        spacing = min(spacing, dist)
        assert dist >= 0.5399 and math.dist(a['head'], b['head']) >= 0.2399, (args, tick)
        for i, player in enumerate((a, b)):
            assert 0 <= player['balance'] <= 1 and 0 <= player['feet'][1] <= 0.82, (args, tick)
            assert math.dist(player['head'], frame['ball']) > 0.222, (args, tick, player, frame['ball'])
            assert math.hypot(*player['velocity']) < 12, (args, tick)
            if tick:
                assert math.dist(player['feet'], frames[tick-1]['players'][i]['feet']) < 0.105, (args, tick)
            peak[i] = max(peak[i], player['feet'][1])
    assert abs(spacing-stats['min_spacing_m']) < 1e-5
    for i, jump in enumerate(stats['jumps']):
        assert 0 <= jump['takeoff_tick'] < jump['landing_tick'] < 361
        assert abs(peak[i]-jump['peak_m']) < 1e-5
        assert abs(peak[i]-jump['takeoff_speed']**2/19.62) < 0.0002, (args, jump)
        assert frames[-1]['players'][i]['feet'][1] == 0
    touches = stats['touches']
    assert len(touches) < 10, (args,len(touches))
    heads = [t for t in touches if t['part'] == 'head']
    assert stats['first_header'] == (heads[0]['player'] if heads else None)
    assert data['outcome']['impact'] == (heads[0]['impact'] if heads else None)
    last = -1
    for tap in touches:
        hit = tap['impact']
        assert last <= hit['time_s']
        last = hit['time_s']
        t = tap['tick']
        u = last*120 - t + 1
        assert -0.0001 <= u <= 1.0001
        assert abs(0.43*math.dist(hit['outgoing'],hit['incoming'])-hit['impulse_ns']) < 0.0001
        if tap['part'] == 'head':
            i = ('attacker', 'defender').index(tap['player'])
            start, end = [f['players'][i]['head'] for f in frames[t-1:t+1]]
            center = [x+(y-x)*u for x,y in zip(start,end)]
            assert abs(math.dist(center,hit['point'])-0.115) < 0.0002, (args, t, tap)


def compare(left, right, args):
    a,b = left['duel'], right['duel']
    for key in ['first_header','first_contact_tick','contact_ticks','aerial_ticks','jumps']:
        assert a[key] == b[key], (args,key)
    assert left['goal_tick'] == right['goal_tick'] and left['header_tick'] == right['header_tick'], args
    for x,y in zip(a['touches'], b['touches'], strict=True):
        for k in ['player','part','tick']:
            assert x[k] == y[k], (args,k)
        v = y['impact']['outgoing']
        assert math.dist(x['impact']['outgoing'],[-v[0], v[1], v[2]]) < 0.001, args


def main():
    rows=[]
    with tempfile.TemporaryDirectory() as folder:
        path=Path(folder)/'trial.json'
        for scene in SCENES:
            for delivery in DELIVERIES:
                base=json.loads((ROOT/f"client/godot/{'demo' if delivery=='standard' else delivery}.json").read_bytes())
                jump=base['cross']['jump_ms']
                for ta in [jump-125,jump,jump+125]:
                    for td in [jump-125,jump,jump+125]:
                        args=['--duel',scene,'--preset',delivery,'--jump-ms',ta,'--defender-jump-ms',td]
                        left=run(args,path)
                        right=run(args+['--right'],path)
                        compare(left,right,args)
                        for wing,r in [('left',left),('right',right)]:
                            d=r['duel']
                            rows.append([scene,delivery,wing,ta,td,d['first_header'],r['header_tick'],r['goal_tick'],
                                         d['contact_ticks'],d['aerial_ticks'],d['impulse_ns'],
                                         *[j['peak_m'] for j in d['jumps']]])
            sample=[r for r in rows if r[0]==scene]
            counts=[sum(r[5]==name for r in sample) for name in ('attacker','defender',None)]
            print(scene, 'attacker / defender / no header', counts,flush=True)
            assert min(counts)>0
        for scene in SCENES:
            for mass,height,speed,brace in [(50,1.55,2,0),(115,2.1,4,1),(60,2.0,4,0),(100,1.6,2,1)]:
                args=['--duel',scene,'--attacker-mass',mass,'--attacker-height',height,'--jump-speed',speed,
                      '--attacker-brace',brace,'--defender-mass',165-mass,'--defender-jump-speed',6-speed]
                compare(run(args,path),run(args+['--right'],path),args)
        args=['--duel','shield','--preset','driven']
        result=run(args,path)
        original=path.read_bytes()
        assert result==run(args)==run(args,path) and original==path.read_bytes()
    with OUT.open('w', newline='') as f:
        w=csv.writer(f)
        w.writerow(['scene','delivery','wing','attacker_ms','defender_ms','first_header','header_tick',
                    'goal_tick','contact_ticks','aerial_ticks','impulse_ns','attacker_peak_m','defender_peak_m'])
        w.writerows(rows)
    print(f"{len(rows)} trials, 32 attribute boundary trials and deterministic replay passed. {OUT}")


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError("Requires Python assertions")
    main()
