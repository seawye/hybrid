#!/usr/bin/env python3
"""Repeat a recorded check in an isolated checkout."""
import argparse
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess as sp
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def output(*args):
    return sp.check_output(args, text=True, cwd=ROOT).strip()


def sweep_commands(folder):
    report = (folder / 'worldgen-sweep.md').read_text()
    seed = re.search(r'--seed (\d+)', report)[1]
    commands = []
    for kind, world, x, z, size, total, equal in re.findall(
            r'\| (\w+) seed (-?\d+) chunks (-?\d+),(-?\d+) \+(\d+) \| (\d+) \| (\d+) ', report):
        if total != equal:
            commands.append(['worldgen', 'sweep', '--world-seed', world, '--kinds', kind,
                             '--area', f'{x},{z},{size}'])
    commands.append(['worldgen', 'sweep', '--seed', seed, '--seeds', '4'])
    return commands


def diagnose(args):
    folder, step = args.directory, args.step
    require(re.fullmatch('[a-z0-9_-]+', step), 'invalid step')
    sha = output('git', 'rev-parse', 'HEAD')
    base = ROOT / 'target/diagnose'
    base.mkdir(parents=True, exist_ok=True)
    job = Path(tempfile.mkdtemp(dir=base, prefix=step + '-'))
    print('Diagnostic output:', job, flush=True)
    home, checkout = job / 'home', job / 'src'
    home.mkdir()
    (job / 'tmp').mkdir()
    env = {**os.environ, 'HOME': str(home), 'TMPDIR': str(job / 'tmp'), 'CHECK_SHA': sha,
           'CARGO_HOME': os.getenv('CARGO_HOME', str(Path.home() / '.cargo')),
           'RUSTUP_HOME': os.getenv('RUSTUP_HOME', str(Path.home() / '.rustup')),
           'SWEEP_REFERENCES': str(base / 'references'), 'XDG_CACHE_HOME': str(home / '.cache')}
    for k in ('CHECK_PLAN', 'CARGO_TARGET_DIR', 'HYBRID_CACHE', 'HYBRID_PARITY_PROFILE'):
        env.pop(k, None)
    env['CARGO_TARGET_DIR'] = str(base / 'build')
    env['HYBRID_DIAGNOSE'] = '1'
    if (folder / 'steps.txt').exists() or (folder / 'done.txt').exists():
        steps = folder / 'steps.txt'
        if steps.exists():
            plan = steps.read_text().splitlines()
        else:
            plan = [line.split('\t')[0] for line in (folder / 'done.txt').read_text().splitlines()]
        if step == 'loadtest' and step in plan:
            commands = [['loadtest', '--fresh-world', '--steps', '1000,2000,2500']]
        else:
            group = [s.split() for s in plan if s.startswith(('bench ' + step + ' ', 'weak ' + step + ' '))]
            require(group, 'scenario not in run')
            commands = [['bench', 'probe']] if step == 'proxy' else []
            for kind in sorted({s[0] for s in group}):
                cmd = ['bench', step]
                if kind == 'weak':
                    cmd += ['--limits', '1c1g']
                if step in ('spread', 'weak'):
                    cmd += ['--repeat', '3']
                commands.append(cmd)
    elif step == 'worldgen-sweep':
        commands = sweep_commands(folder)
    elif step == 'parity-fuzz':
        require(args.extra and args.extra[0].isdigit(), 'provide the failing seed')
        commands = [['parity', 'fuzz', '--seed', args.extra[0], '--count', '1', '--report-divergences']]
        if len(args.extra) > 1:
            commands.append(['parity', 'fuzz', '--replay', str(Path(args.extra[1]).resolve()), '--report-divergences'])
    else:
        event = json.loads((folder / 'events' / (step + '.json')).read_text())
        recorded = event['args']
        require(event['step'] == step and recorded, 'unsupported or missing step')
        if step == 'parity-coverage' and '--history' in recorded:
            recorded = recorded[:recorded.index('--history')]
        if recorded[:1] == ['--ticks']:
            require(args.extra and len(recorded) == 10 and
                    recorded[2:4] == ['--segments', '--resyncs'] and recorded[5] == '--shrink-rounds'
                    and recorded[7] == '--jobs' and recorded[9] == '--report-divergences'
                    and all(recorded[i].isdigit() for i in [1, 4, 6, 8]), 'provide the recording')
            rec = Path(args.extra[0]).resolve()
            require(rec.name == step and (rec / 'packets.jsonl').is_file(), 'recording mismatch')
            shutil.copytree(rec, job / step, ignore=shutil.ignore_patterns('replay'))
            env['HYBRID_PARITY_PROFILE'] = 'release-fast'
            commands = [['parity', 'replay', str(job / step), *recorded]]
        else:
            require(recorded[:2] == ['cargo', 'xtask'] and recorded[2] in
                    ('parity', 'light', 'roundtrip', 'robustness', 'multiversion') and
                    all(re.fullmatch('[a-zA-Z0-9_/-]+', arg) and not arg.startswith('/') and
                        arg not in ('--adopt', '--history', '--progress', '--session', '--vanilla-cache')
                        for arg in recorded), 'unsupported diagnostic step')
            commands = [recorded[2:]]
    sp.run(['git', 'worktree', 'add', '--detach', checkout, sha], check=True)
    try:
        if step.startswith('parity-') and (folder / 'coverage.json').exists():
            coverage = checkout / 'target/parity-coverage'
            coverage.mkdir(parents=True)
            shutil.copy(folder / 'coverage.json', coverage)
        failed = False
        for i, command in enumerate(commands):
            print(shlex.join(['cargo', 'xtask', *command]), flush=True)
            result = sp.run(['cargo', 'xtask', *command], cwd=checkout, env=env)
            failed |= result.returncode != 0
            if command[:2] == ['bench', step] and not result.returncode:
                files = list((checkout / 'target/bench').glob('*/results.json'))
                require(len(files) == 1, 'missing or ambiguous diagnostic result')
                cmd = ['cargo', 'xtask', 'bench', 'gate', files[0], '--scenarios', step]
                if '--limits' in command:
                    cmd += ['--baseline', 'benchmarks/1c1g/results-1c1g.json',
                            '--history', 'benchmarks/1c1g/history-1c1g.json']
                failed |= sp.run(cmd, cwd=checkout, env=env).returncode != 0
            for name in ('worldgen-sweep', 'light-sweep', 'parity-fuzz', step, 'bench', 'loadtest'):
                report = checkout / 'target' / name
                if report.is_dir():
                    report.rename(job / f'{i}-{name}')
        require(not failed, 'diagnostic findings')
    finally:
        sp.run(['git', 'worktree', 'remove', '--force', checkout], check=True)
        shutil.rmtree(home)
        shutil.rmtree(job / 'tmp')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('step', nargs='?')
    parser.add_argument('extra', nargs='*')
    args = parser.parse_args()
    args.directory = args.directory.resolve()
    os.chdir(ROOT)
    require(args.step, 'provide a step')
    diagnose(args)


if __name__ == '__main__':
    try:
        main()
    except (OSError, sp.CalledProcessError, ValueError, IndexError, KeyError) as error:
        sys.exit(f'Check incomplete: {error}')
