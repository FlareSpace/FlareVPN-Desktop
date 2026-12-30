import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const version = '1.14.12';
const root = fileURLToPath(new URL('.', import.meta.url));
const source = resolve(process.argv[2] ?? join(root, '..', 'sing-box-flare'));
const revision = execFileSync('git', ['describe', '--tags', '--always'], {
    cwd: source,
    encoding: 'utf8',
}).trim();
if (revision !== `v${version}` && !revision.startsWith(`v${version}-`)) {
    throw new Error(`Expected sing-box v${version}, found ${revision}`);
}
const destination = join(root, 'backend', 'bin');
const tags = readFileSync(join(source, 'release', 'DEFAULT_BUILD_TAGS_OTHERS'), 'utf8').trim();
const releaseFlags = readFileSync(join(source, 'release', 'LDFLAGS'), 'utf8').trim();
const flags = `-X github.com/sagernet/sing-box/constant.Version=${version} ${releaseFlags} -s -w -buildid=`;
const targets = [
    ['linux', 'sing-box-x86_64-unknown-linux-gnu'],
    ['windows', 'sing-box-x86_64-pc-windows-msvc.exe'],
];

mkdirSync(destination, { recursive: true });
const staging = mkdtempSync(join(destination, '.build-'));
try {
    for (const [platform, filename] of targets) {
        execFileSync(process.env.GO_BINARY || 'go', [
            'build', '-trimpath', '-tags', tags, '-ldflags', flags,
            '-o', join(staging, filename), './cmd/sing-box',
        ], {
            cwd: source,
            env: { ...process.env, GOOS: platform, GOARCH: 'amd64', CGO_ENABLED: '0' },
            stdio: 'inherit',
        });
    }

    for (const [, filename] of targets) {
        renameSync(join(staging, filename), join(destination, filename));
    }
} finally {
    rmSync(staging, { recursive: true, force: true });
}
